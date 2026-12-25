import { afterEach, beforeEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { publicApi } from "../api";
import { signedInPerson, testServer } from "../testing";
import { APIConnectionError, type ApplicationBody, connect, readMail } from "./client";

testServer();

const jane = "5b0f2f3e-0c1d-4f6b-9a53-0d6f5d1f6a11";
const sent: { url: string; headers: Headers; body: unknown }[] = [];
let answer: () => Promise<Response>;
const network = spyOn(globalThis, "fetch").mockImplementation((async (url: string, init: RequestInit) => {
  sent.push({ url: String(url), headers: new Headers(init.headers), body: init.body && JSON.parse(String(init.body)) });
  return answer();
}) as unknown as typeof fetch);
const out = spyOn(console, "log").mockImplementation(() => {});
beforeEach(() => {
  answer = async () => Response.json({ applicationId: "app_1", status: "QUEUED", address: "jane@inbox.example.com" });
});
afterEach(() => {
  sent.length = 0;
  network.mockClear();
  out.mockClear();
});

const candidate = { firstName: "Jane", lastName: "Doe", email: "jane@inbox.example.com", phone: "+1 312 555 0123" };
const body: ApplicationBody = { listingId: "job_austin", candidate, reviewBeforeSubmit: true };
const ids = () => ({ idempotencyKey: randomUUID(), requestId: randomUUID() });

test("every call is made with our one key, and is about this person alone", async () => {
  const service = connect(jane);
  await service.application("app_1");
  await service.answer("app_1", []);
  await service.review("app_1", { reviewId: "r", decision: "reject" });
  expect(await service.createInbox({ firstName: "Jane" })).toBe("jane@inbox.example.com");
  await service.message("msg_1");
  await service.deleteMember();
  await service.searchJobs({ q: "nurse" });
  await service.job("job_austin");
  expect(sent).toHaveLength(8);
  for (const [at, { headers }] of sent.entries()) {
    expect(headers.get("Authorization")).toBe("Bearer sk_test_aihawk");
    expect(headers.get("X-Tsenta-Customer")).toBe(jane);
    expect(headers.get("X-Tsenta-Member")).toBe(at < 6 ? `${jane}.me` : null); // jobs are the same for everyone
  }
  expect(sent[3]?.url).toContain(`/${jane}.me/`);
});

test("an application names the member and their inbox, and no customer", async () => {
  const name = ids();
  await connect(jane).apply(body, name);
  expect(sent[0]?.url).toBe("https://service.example.com/v1/applications");
  expect(sent[0]?.body).toEqual({ ...body, mailSource: "tsenta_inbox", externalUserId: `${jane}.me` });
  expect(sent[0]?.headers.get("Idempotency-Key")).toBe(name.idempotencyKey);
  expect(sent[0]?.headers.get("X-Request-Id")).toBe(name.requestId);
  expect(sent[0]?.headers.get("X-Tsenta-Customer")).toBeNull();
});

test("the mail of everyone comes with whose it is", async () => {
  const message = { messageId: "msg_1", from: "jobs@harborlight.example.com" };
  const members = [`${jane}.me`, "me", `${jane}.you`, `${"-".repeat(36)}.me`];
  answer = async () =>
    Response.json({
      messages: members.map((externalUserId) => ({ ...message, externalUserId })),
      nextCursor: "2",
      hasMore: false,
    });
  const page = await readMail("1");
  expect(page.messages.map(({ personId }) => personId)).toEqual([jane, null, null, null]);
  const { searchParams } = new URL(sent[0]?.url ?? "");
  expect(Object.fromEntries(searchParams)).toEqual({ limit: "100", cursor: "1" });
  expect(sent[0]?.headers.get("X-Tsenta-Member")).toBeNull();
});

test("a refusal of our own account is in the log, and never signs anyone out", async () => {
  const { apiKey } = await signedInPerson();
  for (const [status, code] of [
    [401, "invalid_api_key"],
    [402, "credit_required"],
    [403, "forbidden"],
    [429, "jobs_quota_exceeded"],
  ] as const) {
    out.mockClear();
    answer = async () => Response.json({ code, message: "The key sk_test_aihawk is no good." }, { status });
    await expect(connect(jane, 1000).job("job_austin")).rejects.toMatchObject({ status, code });
    const logged = out.mock.calls.map(([line]) => String(line)).filter((line) => line.includes("OUR_ACCOUNT"));
    expect(logged).toHaveLength(1);
    expect(logged[0]).toContain(code);
    expect(logged[0]).not.toContain("sk_test");
  }
  expect(await publicApi.signedIn(apiKey)).not.toBeNull();
});

test("a read the page can do without is given up soon, and not tried again", async () => {
  network.mockImplementationOnce(
    ((_: string, { signal }: RequestInit) =>
      new Promise((_, reject) => signal?.addEventListener("abort", () => reject(signal.reason)))) as typeof fetch,
  );
  const began = Date.now();
  await expect(connect(jane, 50).job("job_austin")).rejects.toBeInstanceOf(APIConnectionError);
  expect(network).toHaveBeenCalledTimes(1);
  expect(Date.now() - began).toBeLessThan(1000);
});

test("being told to wait costs a person a second or two, and then they hear about it", async () => {
  answer = async () => Response.json({ code: "rate_limited" }, { status: 429, headers: { "Retry-After": "20" } });
  const began = Date.now();
  await expect(connect(jane).job("job_austin")).rejects.toMatchObject({ status: 429, retryAfter: 20 });
  expect(network).toHaveBeenCalledTimes(2);
  expect(Date.now() - began).toBeLessThan(3000);
});
