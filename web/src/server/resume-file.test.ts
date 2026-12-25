import { expect, test } from "bun:test";
import { DELETE, GET, PUT } from "../app/api/v1/resume/route";
import { MAX_RESUME_BYTES } from "../contract/schema";
import { resumeText } from "./ai/resume-text";
import { db } from "./db";
import { inventedPdf, signedInPerson, testServer } from "./testing";

testServer();

const none = { params: Promise.resolve({}) };
const request = (key: string, init: RequestInit = {}) =>
  new Request("https://aihawk.example.com/api/v1/resume", {
    ...init,
    headers: { Authorization: `Bearer ${key}`, ...(init.headers as Record<string, string>) },
  });
const versions = async (id: string) =>
  (await db().query("SELECT * FROM resume_versions WHERE person_id = $1", [id])).rows;

test("a resume goes in and comes back byte for byte, and is sealed in between", async () => {
  const { apiKey, person } = await signedInPerson();
  const pdf = inventedPdf();
  const headers = { "X-File-Name": encodeURIComponent('C:\\cv\\Jané "2026".PDF') };
  const put = await PUT(request(apiKey, { method: "PUT", body: pdf, headers }), none);
  expect(put.status).toBe(200);
  expect((await put.json()).resume).toMatchObject({ fileName: "Jané 2026.pdf", bytes: pdf.length });
  const got = await GET(request(apiKey), none);
  expect(got.headers.get("Content-Type")).toBe("application/pdf");
  expect(got.headers.get("Content-Disposition")).toBe(
    `attachment; filename="resume.pdf"; filename*=UTF-8''Jan%C3%A9%202026.pdf`,
  );
  expect(Buffer.from(await got.arrayBuffer()).equals(Buffer.from(pdf))).toBe(true);
  const [kept] = await versions(person.id);
  expect(kept.pdf.includes("%PDF")).toBe(false);
});

test("what the resume says fills what was empty, and never what the person typed", async () => {
  const { api } = await signedInPerson();
  await api.updateProfile({ details: { phone: "+1 312 555 0199" } });
  const { suggestions } = await api.putResume({ bytes: inventedPdf(), fileName: "jane.pdf" });
  expect(suggestions).toEqual({
    firstName: "Jane",
    lastName: "Doe",
    email: "jane.doe@example.com",
    phone: "+1 312 555 0123",
    linkedin: "https://linkedin.com/in/jane-doe-example",
    titles: ["Backend Engineer", "Software Developer"],
  });
  const { details, search, resume } = await api.profile();
  expect(details).toMatchObject({ firstName: "Jane", lastName: "Doe", phone: "+1 312 555 0199" });
  expect(search.titles).toEqual(["Backend Engineer", "Software Developer"]);
  expect(resume?.fileName).toBe("jane.pdf");
});

test("another person's resume does not mix two names", async () => {
  const { api } = await signedInPerson();
  await api.updateProfile({ details: { firstName: "Janet" } });
  await api.putResume({ bytes: inventedPdf(), fileName: "jane.pdf" });
  expect((await api.profile()).details).toMatchObject({ firstName: "Janet", lastName: "" });
});

test("the same file again is the same version, and a new one replaces the old", async () => {
  const { api, person } = await signedInPerson();
  await api.putResume({ bytes: inventedPdf(), fileName: "one.pdf" });
  await api.putResume({ bytes: inventedPdf(), fileName: "two.pdf" });
  expect((await versions(person.id)).map((row) => row.file_name)).toEqual(["two.pdf"]);
  const other = inventedPdf(["Jane Doe", "jane.doe@example.com", "A resume with other words in it. ".repeat(4)]);
  await api.putResume({ bytes: other, fileName: "three.pdf" });
  expect((await versions(person.id)).map((row) => row.file_name)).toEqual(["three.pdf"]);
});

test("a file that cannot be used is refused, and the resume from before stays", async () => {
  const { api, apiKey } = await signedInPerson();
  await api.putResume({ bytes: inventedPdf(), fileName: "good.pdf" });
  const put = (bytes: Uint8Array) => api.putResume({ bytes, fileName: "x.pdf" });
  await expect(put(Buffer.from("PK a Word file"))).rejects.toMatchObject({ status: 422, code: "resume_not_pdf" });
  await expect(put(Buffer.from("%PDF-1.4 broken"))).rejects.toMatchObject({ status: 422, code: "resume_not_pdf" });
  await expect(put(inventedPdf(["scan"]))).rejects.toMatchObject({ status: 422, code: "resume_no_text" });
  const large = await PUT(request(apiKey, { method: "PUT", body: new Uint8Array(MAX_RESUME_BYTES + 1) }), none);
  expect([large.status, (await large.json()).code]).toEqual([413, "resume_too_large"]);
  expect((await api.getResume()).fileName).toBe("good.pdf");
});

test("files nobody has read yet are few a minute, and reading the resume again counts too", async () => {
  const { api, person } = await signedInPerson();
  for (let at = 0; at < 10; at++) await api.putResume({ bytes: inventedPdf(), fileName: "jane.pdf" });
  const eleventh = api.putResume({ bytes: inventedPdf(), fileName: "jane.pdf" });
  await expect(eleventh).rejects.toMatchObject({ status: 429, code: "rate_limited" });
  await resumeText(person);
  const { rows } = await db().query("SELECT count FROM rate_limits WHERE key = $1", [`resume:${person.id}`]);
  expect(rows).toEqual([{ count: 1 }]);
});

test("deleting it leaves no copy", async () => {
  const { api, apiKey, person } = await signedInPerson();
  await api.putResume({ bytes: inventedPdf(), fileName: "jane.pdf" });
  expect((await DELETE(request(apiKey, { method: "DELETE" }), none)).status).toBe(204);
  expect(await versions(person.id)).toEqual([]);
  await expect(api.getResume()).rejects.toMatchObject({ status: 404, code: "no_resume" });
});

test("uploading and deleting at the same moment never wait for each other", async () => {
  const { api } = await signedInPerson();
  const file = { bytes: inventedPdf(), fileName: "jane.pdf" };
  for (let round = 0; round < 6; round++) {
    await db().query("TRUNCATE rate_limits");
    await api.putResume(file);
    const uploads = Array.from({ length: 4 }, () => api.putResume(file));
    await Promise.all([...uploads, api.deleteData(), api.deleteResume(), api.deleteData()]);
  }
});
