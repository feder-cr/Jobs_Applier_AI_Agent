import { afterAll, beforeEach, expect, spyOn, test } from "bun:test";
import { applicationListInput, jobSearchInput, reviewRejectInput } from "@/contract/schema";
import { DELETE } from "../app/api/v1/keys/[keyId]/route";
import { GET } from "../app/api/v1/keys/route";
import { ApiError } from "../contract/errors";
import { db } from "./db";
import { publicRoute, readBytes, readJson, readQuery, route } from "./http";
import { refusal, signedInPerson, testServer, withKey } from "./testing";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
beforeEach(() => out.mockClear());
afterAll(() => out.mockRestore());

const none = { params: Promise.resolve({}) };
const ask = (init: RequestInit & { key?: string } = {}, query = "") => {
  const { key, ...rest } = init;
  const headers = new Headers(rest.headers);
  if (key) headers.set("Authorization", `Bearer ${key}`);
  return new Request(`https://aihawk.example.com/api/v1/test${query}`, { ...rest, headers });
};
const post = (body: BodyInit, key?: string) => ask({ method: "POST", body, key });

test("the keys of a person over HTTP: list and revoke", async () => {
  const { apiKey, person } = await signedInPerson();
  const laptop = await withKey(person.id);
  const listed = await GET(ask({ key: laptop.apiKey }), none);
  expect(listed.status).toBe(200);
  expect(listed.headers.get("Cache-Control")).toBe("no-store");
  expect((await listed.json()).keys).toMatchObject([{ current: true }, { current: false }]);
  const { keyId } = laptop.person;
  const revoked = await DELETE(ask({ method: "DELETE", key: apiKey }), { params: Promise.resolve({ keyId }) });
  expect([revoked.status, await revoked.text()]).toEqual([204, ""]);
  expect((await GET(ask({ key: laptop.apiKey }), none)).status).toBe(401);
});

test("without a key that opens an account, the answer is signed_out and the handler never runs", async () => {
  const { apiKey } = await signedInPerson();
  let ran = 0;
  const handler = route(async () => {
    ran++;
  });
  const wrong = [undefined, "ahk_nope", "x y"].map((key) => ask({ key }));
  for (const request of [...wrong, ask({ headers: { Authorization: apiKey } }), ask({}, `?key=${apiKey}`)]) {
    const response = await handler(request, none);
    expect(response.status).toBe(401);
    expect(response.headers.get("WWW-Authenticate")).toBe("Bearer");
    expect(await response.json()).toEqual({
      code: "signed_out",
      message: "You are signed out. Sign in to go on.",
    });
  }
  expect(ran).toBe(0);
  expect((await handler(ask({ key: apiKey }), none)).status).toBe(204);
  expect(ran).toBe(1);
});

test("a refusal carries its code, its words, its facts and when to come back", async () => {
  const { person, apiKey } = await signedInPerson();
  await db().query("INSERT INTO rate_limits VALUES ($1, 300, now() + interval '20 seconds')", [`person:${person.id}`]);
  const response = await GET(ask({ key: apiKey }), none);
  expect(response.status).toBe(429);
  expect(response.headers.get("Retry-After")).toBe("20");
  expect(response.headers.get("Cache-Control")).toBe("no-store");
  expect(await response.json()).toEqual({
    code: "rate_limited",
    message: "Too many requests. Try again in 20 seconds.",
    retryAfterSeconds: 20,
  });
});

test("anything unexpected is a 503 with an id, and its detail stays in the log", async () => {
  const handler = publicRoute(async () => {
    throw new TypeError("resume of jane.doe@example.com");
  });
  const response = await handler(ask({}, "?title=nurse"), none);
  expect(response.status).toBe(503);
  const answer = await response.json();
  expect(answer).toEqual({
    code: "unavailable",
    message: "AIHawk cannot do this right now. Try again in a minute.",
    errorId: expect.any(String),
  });
  const line = String(out.mock.calls[0]?.[0]);
  expect(JSON.parse(line)).toMatchObject({ id: answer.errorId, error: "TypeError", path: "/api/v1/test" });
  expect(line).not.toMatch(/jane\.doe|nurse/);
});

test("when the API is busy or away the answer says so, whichever call it was", async () => {
  const { apiKey, service } = await signedInPerson();
  const handler = route(({ me }) => me.job("job_austin"));
  service.next("job", refusal(429, "rate_limited", { retryAfter: 12 }), refusal(500, "internal_error"));
  const busy = await handler(ask({ key: apiKey }), none);
  expect([busy.status, busy.headers.get("Retry-After"), (await busy.json()).code]).toEqual([429, "12", "rate_limited"]);
  const away = await handler(ask({ key: apiKey }), none);
  expect([away.status, (await away.json()).code]).toEqual([503, "unavailable"]);
});

test("input is checked against the contract, and the answer says what is wrong", async () => {
  const handler = publicRoute(async ({ request }) => readJson(request, reviewRejectInput));
  const wrong = await handler(post(JSON.stringify({ reviewId: "" })), none);
  expect(wrong.status).toBe(400);
  expect(await wrong.json()).toMatchObject({ code: "invalid_request", fields: { reviewId: expect.any(String) } });
  expect((await handler(post("{"), none)).status).toBe(400);
  expect(await (await handler(post('{"reviewId":"a\\u0000b"}'), none)).json()).toEqual({ reviewId: "ab" });
  expect((await handler(ask({ method: "POST" }), none)).status).toBe(400);

  const named = { status: 422, code: "invalid_details", message: "Check your details." };
  const ownWords = publicRoute(async ({ request }) => readJson(request, reviewRejectInput, named));
  const refused = await ownWords(post("{}"), none);
  expect(refused.status).toBe(422);
  expect(await refused.json()).toMatchObject({ code: "invalid_details", message: "Check your details." });
});

test("a query is read by its shape", async () => {
  const jobs = (query: string) => readQuery(ask({}, query), jobSearchInput);
  expect(jobs("?title=Nurse&title=Night+nurse&place=&remote=true&postedWithinDays=3&other=1")).toEqual({
    title: ["Nurse", "Night nurse"],
    remote: true,
    postedWithinDays: 3,
  });
  expect(jobs("?remote=false")).toEqual({ remote: false });
  expect(jobs("")).toEqual({});
  for (const query of ["?remote=yes", "?limit=many", "?limit=0", "?sort=oldest", "?title=x"]) {
    expect(() => jobs(query)).toThrow(ApiError);
  }
  expect(readQuery(ask({}, "?status=sent&limit=5"), applicationListInput)).toEqual({ status: "sent", limit: 5 });
});

test("a body stops at its limit, also when it does not say how long it is", async () => {
  const stream = (chunks: number) => {
    let sent = 0;
    return new ReadableStream({
      pull(controller) {
        if (sent++ === chunks) controller.close();
        else controller.enqueue(new Uint8Array(1000));
      },
    });
  };
  expect(await readBytes(post(stream(4)), 4000)).toHaveLength(4000);
  await expect(readBytes(post(stream(5)), 4000)).rejects.toMatchObject({ status: 413, code: "too_large" });
  const endless = new ApiError(413, "resume_too_large", "Your resume is over 4 MB.");
  await expect(readBytes(post(stream(Number.POSITIVE_INFINITY)), 4000, endless)).rejects.toBe(endless);
});
