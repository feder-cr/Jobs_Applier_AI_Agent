import { expect, test } from "bun:test";
import { POST as readUpload } from "../../app/api/v1/resume/draft/read-upload/route";
import { GET as getDraft, PUT as putDraft } from "../../app/api/v1/resume/draft/route";
import { POST as useDraft } from "../../app/api/v1/resume/draft/use/route";
import { POST as render } from "../../app/api/v1/resume/render/route";
import { DELETE as deleteUpload } from "../../app/api/v1/resume/route";
import { POST as approve } from "../../app/api/v1/resume/tailored/[listingId]/approve/route";
import { GET as tailoredPdf } from "../../app/api/v1/resume/tailored/[listingId]/pdf/route";
import {
  DELETE as deleteTailored,
  GET as getTailored,
  PUT as putTailored,
} from "../../app/api/v1/resume/tailored/[listingId]/route";
import { GET as listTailored } from "../../app/api/v1/resume/tailored/route";
import type { ResumeDocument, ResumeLook } from "../../contract/schema";
import { emptyDocument, fileNameFor } from "../../resume/document";
import { readResume } from "../../resume/read";
import { renderResume } from "../../resume/render";
import { buyer, engineer, nurse } from "../../resume/samples";
import { db, transaction } from "../db";
import { inventedPdf, readyPerson, refusal, signedInPerson, testServer } from "../testing";
import type { Candidate } from "../tsenta/client";
import { approvedResumeFor, eraseResumes, structuredFor, tailoredStateFor } from ".";
import { fieldsOf } from "./fields";

testServer();

const look: ResumeLook = { template: "modern", paper: "letter", language: "en" };
type Route<Params> = (request: Request, context: { params: Promise<Params> }) => Promise<Response>;

/** One request, as a client makes it. */
const ask = async <Params extends object>(
  handler: Route<Params>,
  key: string,
  { body, params = {} as Params }: { body?: unknown; params?: Params } = {},
) => {
  const init = body === undefined ? {} : { method: "POST", body: JSON.stringify(body) };
  const request = new Request("https://aihawk.example.com/api/v1/resume/test", {
    ...init,
    headers: { Authorization: `Bearer ${key}` },
  });
  const response = await handler(request, { params: Promise.resolve(params) });
  const isJson = response.headers.get("Content-Type")?.includes("json");
  return { status: response.status, headers: response.headers, data: isJson ? await response.json() : response };
};
const job = (listingId = "job_austin") => ({ params: { listingId } });

const withUpload = async (document: ResumeDocument = nurse) => {
  const someone = await signedInPerson();
  await someone.api.putResume({ bytes: await renderResume(document, look), fileName: "mine.pdf" });
  return someone;
};
const withDraft = async (document: ResumeDocument = nurse) => {
  const someone = await signedInPerson();
  await someone.api.resumes.saveDraft({ document, look });
  return someone;
};
const reworded = (document: ResumeDocument, highlight: string) => {
  const copy = structuredClone(document);
  copy.work[0]?.highlights.splice(0, 1, highlight);
  return copy;
};
const TRIAGE = "Triage of up to 40 patients per shift in an emergency department of 32 beds.";
const better = reworded(nurse, TRIAGE);

test("without a resume the draft is empty, with what they told us about themselves", async () => {
  const { api, apiKey } = await signedInPerson("dana@example.com");
  await api.updateProfile({
    details: {
      firstName: "Dana",
      lastName: "Whitlock",
      country: "DE",
      city: "Köln",
      linkedin: "linkedin.com/in/dana-x",
    },
  });
  const { status, data } = await ask(getDraft, apiKey);
  expect(status).toBe(200);
  expect(data).toEqual({
    document: {
      ...emptyDocument(),
      basics: {
        ...emptyDocument().basics,
        name: "Dana Whitlock",
        email: "dana@example.com",
        location: { city: "Köln", region: null, countryCode: "DE" },
        profiles: [{ network: "LinkedIn", url: "https://linkedin.com/in/dana-x" }],
      },
    },
    look: { template: "classic", paper: "a4", language: "en" },
    unsure: [],
    updatedAt: null,
  });
  expect(await ask(readUpload, apiKey, { body: {} })).toMatchObject({ status: 404, data: { code: "no_resume" } });
});

test("with an upload the draft is what the PDF says, and what was guessed is named", async () => {
  const { apiKey } = await withUpload();
  const { data } = await ask(getDraft, apiKey);
  expect(data.document.work).toEqual(nurse.work);
  expect(data.unsure).toContain("work.0.position");
  expect(data).toMatchObject({ look: { template: "classic", paper: "letter", language: "en" }, updatedAt: null });
  const german = await withUpload(buyer);
  expect((await ask(getDraft, german.apiKey)).data.look).toEqual({ template: "classic", paper: "a4", language: "de" });
});

test("a guess nobody has checked stays marked in a saved draft, and one whose text is gone does not", async () => {
  const { apiKey } = await withUpload();
  const document = structuredClone(nurse);
  document.work.length = 1;
  const unsure = ["work.0.position", "work.1.position"];
  await ask(putDraft, apiKey, { body: { document, look, unsure } });
  expect((await ask(getDraft, apiKey)).data.unsure).toEqual(["work.0.position"]);
});

test("a draft written from an older one does not take the place of a newer one, nor bring back a deleted one", async () => {
  const { api, apiKey } = await signedInPerson();
  const save = (name: string, replaces?: string | null) => {
    const document = { ...nurse, basics: { ...nurse.basics, name } };
    return ask(putDraft, apiKey, { body: { document, look, replaces } });
  };
  const now = async () => (await ask(getDraft, apiKey)).data;
  const first = await save("First", null);
  expect(first.status).toBe(200);
  expect(await save("From nothing", null)).toMatchObject({ status: 409, data: { code: "draft_changed" } });
  await Bun.sleep(5);
  const second = await save("Second", (await now()).updatedAt);
  expect(second.status).toBe(200);
  expect(await save("Older tab", first.data.updatedAt)).toMatchObject({ status: 409 });
  expect((await now()).document.basics.name).toBe("Second");
  await Bun.sleep(5);
  expect((await save("Whatever is there")).status).toBe(200);
  const { updatedAt } = await now();
  await api.deleteData();
  expect(await save("Back again", updatedAt)).toMatchObject({ status: 409 });
  expect((await now()).updatedAt).toBeNull();
});

test("a saved draft stays until it is changed, whatever is uploaded, and the upload can be read again", async () => {
  const { api, apiKey } = await withUpload();
  const saved = await ask(putDraft, apiKey, { body: { document: better, look } });
  expect(saved).toMatchObject({ status: 200, data: { document: better, look, unsure: [] } });
  await api.putResume({ bytes: await renderResume(engineer, look), fileName: "other.pdf" });
  expect((await ask(getDraft, apiKey)).data).toEqual(saved.data);
  const again = await ask(readUpload, apiKey, { body: {} });
  expect(again.data.document.basics.name).toBe(engineer.basics.name);
  expect((await ask(getDraft, apiKey)).data).toEqual(saved.data);
  expect((await ask(putDraft, apiKey, { body: { document: better } })).status).toBe(400);
});

test("a PDF with no resume in it says so, and the draft begins empty", async () => {
  const { api, apiKey } = await signedInPerson("someone@example.com");
  await api.putResume({
    bytes: inventedPdf(Array(4).fill("nothing in here has the form of a resume at all")),
    fileName: "x.pdf",
  });
  expect(await ask(readUpload, apiKey, { body: {} })).toMatchObject({ status: 422, data: { code: "resume_not_read" } });
  expect((await ask(getDraft, apiKey)).data.document.work).toEqual([]);
});

test("a draft is drawn as a PDF, and a refusal says which characters are missing", async () => {
  const { apiKey } = await signedInPerson();
  const { status, headers, data } = await ask(render, apiKey, { body: { document: nurse, look } });
  expect([status, headers.get("Content-Type")]).toEqual([200, "application/pdf"]);
  const pdf = new Uint8Array(await data.arrayBuffer());
  expect((await readResume(pdf))?.document.basics.name).toBe("Dana Whitlock");
  const refused = await ask(render, apiKey, { body: { document: reworded(nurse, "Won 賞 twice."), look } });
  expect(refused).toMatchObject({ status: 422, data: { code: "cannot_print", characters: ["賞"] } });
});

test("the same draft is drawn once, and only so many new ones a minute", async () => {
  const { api, person } = await signedInPerson();
  const drawn = async () =>
    (await db().query("SELECT count FROM rate_limits WHERE key = $1", [`resume:${person.id}`])).rows[0]?.count;
  const [one, two] = await Promise.all([
    api.resumes.render({ document: nurse, look }),
    api.resumes.render({ document: nurse, look }),
  ]);
  expect(Buffer.compare(one, two)).toBe(0);
  expect(await drawn()).toBe(1);
  await api.resumes.render({ document: nurse, look: { ...look, paper: "a4" } });
  expect(await drawn()).toBe(2);
  await db().query("UPDATE rate_limits SET count = 60 WHERE key = $1", [`resume:${person.id}`]);
  await expect(api.resumes.render({ document: better, look })).rejects.toMatchObject({ status: 429 });
  await api.resumes.render({ document: nurse, look }); // from memory
  await db().query("DELETE FROM rate_limits WHERE key = $1", [`resume:${person.id}`]);
  await api.resumes.render({ document: better, look }); // a refusal is not remembered
});

test("the draft becomes the resume that goes with applications, and says its fields", async () => {
  const { api, apiKey, person } = await withDraft(engineer);
  const { status, data } = await ask(useDraft, apiKey, { body: {} });
  expect(status).toBe(200);
  expect(data.resume.fileName).toBe("Zofia-Wojcik.pdf");
  expect((await api.profile()).details).toMatchObject({ firstName: "Zofia", lastName: "Wójcik" });
  const { bytes } = await api.getResume();
  expect((await readResume(bytes))?.document.work).toEqual(engineer.work);
  expect((await structuredFor(person))?.workHistory).toHaveLength(6);
  // A later change of the draft is not in the PDF, so it is not in the fields.
  await api.resumes.saveDraft({ document: nurse, look });
  expect((await structuredFor(person))?.workHistory).toHaveLength(6);
  // An upload takes its place, and nobody has checked what that one says.
  await api.putResume({ bytes: await renderResume(nurse, look), fileName: "mine.pdf" });
  expect(await structuredFor(person)).toBeNull();
});

test("an unfinished draft is not used, and neither is none", async () => {
  const { api, apiKey } = await signedInPerson();
  expect(await ask(useDraft, apiKey, { body: {} })).toMatchObject({ status: 409, data: { code: "no_draft" } });
  const document = { ...emptyDocument(), basics: { ...emptyDocument().basics, name: "Dana Whitlock" } };
  await api.resumes.saveDraft({ document, look });
  expect(await ask(useDraft, apiKey, { body: {} })).toMatchObject({ status: 422, data: { code: "resume_unfinished" } });
});

test("a version for one job: proposed, read, changed, approved, and then it goes with the application", async () => {
  const { apiKey, person } = await withDraft();
  const proposed = await ask(putTailored, apiKey, { ...job(), body: { document: better } });
  const change = { path: "work.0.highlights.0", before: nurse.work[0]?.highlights[0], after: TRIAGE };
  expect(proposed).toMatchObject({
    status: 200,
    data: { listingId: "job_austin", jobTitle: "Backend Engineer", company: "Harborlight", state: "proposed", look },
  });
  expect(proposed.data.changes).toEqual([change]);
  expect((await ask(getTailored, apiKey, job())).data).toEqual(proposed.data);
  expect(await tailoredStateFor(person, "job_austin")).toBe("proposed");
  // Nobody said yes yet.
  expect(await approvedResumeFor(person, "job_austin")).toBeNull();

  // Their own resume, their own words: nothing they add is checked.
  const edited = structuredClone(better);
  edited.work[0]?.highlights.push("Speak Portuguese with 200 patients a year.");
  const approved = await ask(approve, apiKey, { ...job(), body: { document: edited } });
  expect(approved).toMatchObject({ status: 200, data: { state: "approved", document: edited } });
  expect(approved.data.changes).toEqual([
    change,
    { path: "work.0.highlights.3", before: null, after: "Speak Portuguese with 200 patients a year." },
  ]);
  expect(await tailoredStateFor(person, "job_austin")).toBe("approved");
  const sent = await approvedResumeFor(person, "job_austin");
  expect(sent?.fileName).toBe("Dana-Whitlock.pdf");
  expect((await readResume(sent?.bytes ?? new Uint8Array()))?.document.work).toEqual(edited.work);
  const { data: pdf } = await ask(tailoredPdf, apiKey, job());
  expect(Buffer.from(await pdf.arrayBuffer()).equals(Buffer.from(sent?.bytes ?? []))).toBe(true);
  expect(await approvedResumeFor(person, "job_berlin")).toBeNull();
});

test("the application to that job goes with it and with what the resume says in fields, the others as usual", async () => {
  const { api, service } = await readyPerson();
  await api.resumes.saveDraft({ document: nurse, look });
  await api.resumes.useDraft();
  await api.resumes.propose("job_austin", better);
  await api.resumes.propose("job_berlin", better);
  await api.resumes.approveTailored("job_austin", better);
  expect((await api.job("job_austin")).tailoredResume).toBe("approved");
  expect((await api.job("job_berlin")).tailoredResume).toBe("proposed");
  const jobs = [{ listingId: "job_austin" }, { listingId: "job_berlin" }];
  const { results } = await api.apply({ requestId: crypto.randomUUID(), jobs });
  expect(results.map(({ ok }) => ok)).toEqual([true, true]);
  const sent = service.made("apply") as { body: { listingId: string; candidate: Candidate } }[];
  const highlight = async (listingId: string) => {
    const candidate = sent.find(({ body }) => body.listingId === listingId)?.body.candidate;
    expect(candidate?.skills).toContain("Epic");
    expect(candidate?.workHistory).toHaveLength(2);
    const read = await readResume(Buffer.from(candidate?.resumeBase64 ?? "", "base64"));
    return read?.document.work[0]?.highlights[0];
  };
  expect(await highlight("job_austin")).toBe(TRIAGE);
  expect(await highlight("job_berlin")).toBe(nurse.work[0]?.highlights[0] ?? "");
});

test("what an AI made up is refused with its place, and nothing is kept", async () => {
  const { apiKey } = await withDraft();
  const invented = reworded(nurse, "Triage of up to 90 patients per shift in Epic and Cerner.");
  const { status, data } = await ask(putTailored, apiKey, { ...job(), body: { document: invented } });
  expect([status, data.code]).toEqual([422, "not_in_resume"]);
  expect(data.problems.map(({ path }: { path: string }) => path)).toEqual(Array(2).fill("work.0.highlights.0"));
  expect((await ask(listTailored, apiKey)).data).toEqual({ tailored: [] });
  const unprintable = reworded(nurse, "Triage of up to 40 patients per shift ✅ in the emergency department.");
  expect(await ask(putTailored, apiKey, { ...job(), body: { document: unprintable } })).toMatchObject({
    status: 422,
    data: { code: "cannot_print" },
  });
});

test("a proposal is measured against the uploaded PDF when nothing was written here", async () => {
  const { apiKey } = await withUpload();
  const { document } = (await ask(getDraft, apiKey)).data;
  const fitted = await ask(putTailored, apiKey, { ...job(), body: { document: reworded(document, TRIAGE) } });
  expect(fitted).toMatchObject({ status: 200, data: { changes: [{ after: TRIAGE }] } });
  const other = await ask(putTailored, apiKey, { ...job(), body: { document: engineer } });
  expect(other).toMatchObject({ status: 422, data: { code: "not_in_resume" } });
  const nobody = await signedInPerson();
  expect(await ask(putTailored, nobody.apiKey, { ...job(), body: { document: better } })).toMatchObject({
    status: 409,
    data: { code: "no_resume" },
  });
});

test("another proposal takes the place of the last one, but never of what the person approved", async () => {
  const { api, apiKey } = await withDraft();
  await api.resumes.propose("job_austin", better);
  const again = reworded(nurse, "Up to 40 patients a shift: triage in a 32-bed emergency department.");
  await api.resumes.propose("job_austin", again);
  expect(await api.resumes.tailored()).toMatchObject([{ document: again }]);
  await api.resumes.approveTailored("job_austin", again);
  expect(await ask(putTailored, apiKey, { ...job(), body: { document: better } })).toMatchObject({
    status: 409,
    data: { code: "already_approved" },
  });
  expect(await api.resumes.tailored()).toMatchObject([{ state: "approved", document: again }]);
  expect((await ask(deleteTailored, apiKey, job())).status).toBe(204);
  await api.resumes.propose("job_austin", better);
});

test("newest first, and each person sees their own", async () => {
  const { api } = await withDraft();
  const other = await withDraft();
  await api.resumes.propose("job_austin", better);
  await api.resumes.propose("job_berlin", better);
  expect((await api.resumes.tailored()).map(({ listingId }) => listingId)).toEqual(["job_berlin", "job_austin"]);
  expect(await other.api.resumes.tailored()).toEqual([]);
  await expect(other.api.resumes.renderTailored("job_austin")).rejects.toMatchObject({ status: 404 });
  await expect(other.api.resumes.approveTailored("job_austin", better)).rejects.toMatchObject({ status: 404 });
  await other.api.resumes.deleteTailored("job_austin");
  expect(await api.resumes.tailored()).toHaveLength(2);
  expect(await ask(getTailored, other.apiKey, job())).toMatchObject({
    status: 404,
    data: { code: "tailored_resume_not_found" },
  });
});

test("a job that is gone is refused, and one that the API says nothing about has no title", async () => {
  const { api, service } = await withDraft();
  await expect(api.resumes.propose("job_nowhere", better)).rejects.toMatchObject({
    status: 404,
    code: "job_not_found",
  });
  await db().query("TRUNCATE catalog");
  service.next("job", refusal(429, "jobs_quota_exceeded"));
  expect(await api.resumes.propose("job_austin", better)).toMatchObject({ jobTitle: null, company: null });
});

test("two hundred are kept, and then one has to go first", async () => {
  const { api, person } = await withDraft();
  await api.resumes.propose("job_austin", better);
  await db().query(
    `INSERT INTO tailored_resumes (person_id, listing_id, state, content, look)
     SELECT person_id, 'job_' || n, 'proposed', content, look FROM tailored_resumes, generate_series(1, 199) n
     WHERE person_id = $1`,
    [person.id],
  );
  await expect(api.resumes.propose("job_berlin", better)).rejects.toMatchObject({ code: "too_many_resumes" });
  await api.resumes.propose("job_austin", better); // it is there already
  await api.resumes.deleteTailored("job_7");
  await api.resumes.propose("job_berlin", better);
});

test("nothing they wrote can be read in the database", async () => {
  const { api, person } = await withDraft();
  await api.resumes.propose("job_austin", better);
  await api.resumes.approveTailored("job_austin", better);
  await api.resumes.useDraft();
  for (const table of ["resume_drafts", "built_resumes", "tailored_resumes"]) {
    const { rows } = await db().query(`SELECT * FROM ${table} WHERE person_id = $1`, [person.id]);
    expect(rows).toHaveLength(1);
    const seen = Object.values(rows[0])
      .map((value) => (Buffer.isBuffer(value) ? value.toString("latin1") : JSON.stringify(value)))
      .join();
    expect(seen).not.toMatch(/Whitlock|Lakeside|Triage|%PDF/);
  }
});

test("deleting the resume deletes everything made from it", async () => {
  const { api, apiKey, person } = await withDraft();
  const other = await withDraft();
  await api.resumes.useDraft();
  await api.resumes.propose("job_austin", better);
  await api.resumes.approveTailored("job_austin", better);
  expect((await ask(deleteUpload, apiKey)).status).toBe(204);
  for (const table of ["resume_drafts", "built_resumes", "tailored_resumes", "resume_versions"]) {
    const { rows } = await db().query(`SELECT 1 FROM ${table} WHERE person_id = $1`, [person.id]);
    expect(rows).toEqual([]);
  }
  expect(await approvedResumeFor(person, "job_austin")).toBeNull();
  expect((await other.api.resumes.draft()).updatedAt).not.toBeNull();
  // The other way it is called: with all of the data, in a transaction of its own that may still fail.
  const undone = transaction(async (on) => {
    await eraseResumes(other.person.id, on);
    throw new Error("Something else failed.");
  });
  await expect(undone).rejects.toThrow();
  expect((await other.api.resumes.draft()).updatedAt).not.toBeNull();
});

test("the fields say what the resume says, in the shapes the API takes", () => {
  const { workHistory, education, skills, links } = fieldsOf(engineer);
  expect(workHistory?.[0]).toMatchObject({
    employer: "Northmoor Freight Ltd",
    title: "Senior Backend Engineer",
    location: "London, UK",
    start: "2022-03",
    end: null,
  });
  expect(workHistory?.[0]?.description?.split("\n")).toEqual(engineer.work[0]?.highlights);
  expect(workHistory?.[1]).toMatchObject({ start: "2019-01", end: "2022-02" });
  expect(education?.[1]).toEqual({
    school: "Example University of Kraków",
    degree: "BSc",
    field: "Computer Science",
    start: "2007-10",
    end: "2010-07",
  });
  expect(skills).toContain("C#");
  expect(links).toEqual({
    linkedin: "https://www.linkedin.com/in/example-zofia",
    github: "https://github.com/example-zofia",
    website: "https://zofia.example.com",
  });

  const vague = structuredClone(nurse);
  const [now, before] = vague.work as [(typeof vague.work)[number], (typeof vague.work)[number]];
  now.startDate = "2021"; // no month is made up
  now.highlights = Array(20).fill("x".repeat(400));
  before.startDate = null;
  before.endDate = null; // they did not say that they still work there
  vague.education = [{ ...vague.education[0], studyType: null, endDate: null } as (typeof vague.education)[number]];
  vague.skills = [{ name: "", keywords: Array.from({ length: 120 }, (_, at) => `Skill ${at}`) }];
  const fields = fieldsOf(vague);
  expect(fields.workHistory?.[0]).not.toHaveProperty("start");
  expect(fields.workHistory?.[0]?.end).toBeNull();
  expect(fields.workHistory?.[0]?.description?.length).toBe(7 * 401 - 1);
  expect(fields.workHistory?.[1]).not.toHaveProperty("end");
  expect(fields.education).toEqual([
    { school: "Example State University", degree: "Nursing", start: "2014-08", current: true },
  ]);
  expect(fields.skills).toHaveLength(100);
});

test("the file has the person's name in plain letters", () => {
  const named = (name: string) => fileNameFor({ ...nurse, basics: { ...nurse.basics, name } });
  expect(named("Jörg Süßmayr")).toBe("Jorg-Sussmayr.pdf");
  expect(named("Łukasz O’Neil-Żak, PhD")).toBe("Lukasz-O-Neil-Zak-PhD.pdf");
  expect(named("Nguyễn Thị Hồng Đào")).toBe("Nguyen-Thi-Hong-Dao.pdf");
  expect(named("Олександра Ґудзенко")).toBe("Resume.pdf");
  expect(named("../../etc/passwd")).toBe("Resume.pdf");
});
