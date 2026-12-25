import { afterEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { GET as refreshRoute } from "../../app/api/cron/refresh/route";
import type { ApplyInput, Profile } from "../../contract/schema";
import { publicApi } from "../api";
import { readLeft } from "../balance";
import { db } from "../db";
import { idle } from "../later";
import * as resumes from "../resume";
import { inventedPdf, readyPerson, refusal, type SignedInPerson, signedInPerson, testServer } from "../testing";
import type { ApplicationBody } from "../tsenta/client";
import { refreshDue } from "./refresh";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
afterEach(() => out.mockClear());

const listings = (...ids: string[]) => ids.map((listingId) => ({ listingId }));
const input = (jobs: ApplyInput["jobs"], more: Partial<ApplyInput> = {}): ApplyInput => ({
  requestId: randomUUID(),
  jobs,
  ...more,
});
const rowsOf = async ({ person }: SignedInPerson) =>
  (await db().query("SELECT * FROM applications WHERE person_id = $1 ORDER BY created_at", [person.id])).rows;
type SentCall = { body: ApplicationBody; ids: { idempotencyKey: string; requestId: string } };
const sentTo = ({ service }: SignedInPerson) => service.made("apply") as SentCall[];
/** Uses up their free applications but for so many. */
const leave = ({ person }: SignedInPerson, left: number) =>
  db().query("UPDATE people SET spent = $2 WHERE id = $1", [person.id, 25 - left]);
const left = async ({ person }: SignedInPerson) => (await readLeft(person.id)).total;
const due = (person: SignedInPerson) =>
  db().query("UPDATE applications SET next_read_at = now() WHERE person_id = $1", [person.person.id]);

test("an application says who applies, with what, and that the person reads the form first", async () => {
  const jane = await readyPerson();
  await jane.api.updateProfile({
    details: {
      city: "Chicago",
      linkedin: "https://linkedin.com/in/jane-doe-example",
      workAuthorizations: [
        { country: "DE", authorized: false, needsSponsorship: true },
        { country: "US", authorized: true, needsSponsorship: false },
      ],
    },
  });
  const { results, applicationsLeft } = await jane.api.apply(input(listings("job_austin")));
  expect(results).toMatchObject([
    {
      ok: true,
      listingId: "job_austin",
      application: {
        status: "sending",
        title: "Backend Engineer",
        company: "Harborlight",
        review: true,
        charged: null,
      },
    },
  ]);
  expect(applicationsLeft).toEqual({ free: 24, paid: 0, total: 24 });
  const [sent] = sentTo(jane);
  expect(sent?.body).toEqual({
    listingId: "job_austin",
    reviewBeforeSubmit: true,
    candidate: {
      firstName: "Jane",
      lastName: "Doe",
      email: "jane@inbox.example.com",
      phone: "+1 312 555 0123",
      country: "US",
      postalCode: "60616",
      city: "Chicago",
      links: { linkedin: "https://linkedin.com/in/jane-doe-example" },
      workAuthorizations: [
        { country: "US", authorized: true, needsSponsorship: false },
        { country: "DE", authorized: false, needsSponsorship: true },
      ],
      resumeBase64: Buffer.from(inventedPdf()).toString("base64"),
    },
  });
  const [row] = await rowsOf(jane);
  expect(row.request.includes("Jane")).toBe(false);
});

test("the address companies write to is made once, with the first application", async () => {
  const jane = await readyPerson();
  expect((await jane.api.profile()).mail.address).toBeNull();
  jane.service.next("createInbox", "lost_after");
  await expect(jane.api.apply(input(listings("job_austin")))).rejects.toMatchObject({ status: 503 });
  expect([await left(jane), await rowsOf(jane)]).toEqual([25, []]);
  await jane.api.apply(input(listings("job_austin")));
  await jane.api.apply(input(listings("job_berlin")));
  expect(jane.service.made("createInbox")).toEqual(Array(2).fill({ firstName: "Jane", lastName: "Doe" }));
  expect((await jane.api.profile()).mail.address).toBe("jane@inbox.example.com");
});

test("without review the form goes out as it was filled in, and only when the person asked for that", async () => {
  const jane = await readyPerson();
  const { results } = await jane.api.apply(input(listings("job_austin"), { review: false }));
  expect(results).toMatchObject([{ ok: true, application: { review: false } }]);
  expect(sentTo(jane)[0]?.body.reviewBeforeSubmit).toBe(false);
});

test("an answer that was lost never means a second application", async () => {
  const jane = await readyPerson();
  const call = input(listings("job_austin", "job_berlin"));
  jane.service.next("apply", "lost_after", "lost_before");
  const first = await jane.api.apply(call);
  expect(first.results).toMatchObject([
    { ok: true, application: { status: "sending" } },
    { ok: true, application: { status: "sending" } },
  ]);
  const again = await jane.api.apply(call);
  expect(again.results.map(({ application }) => application?.applicationId)).toEqual(
    first.results.map(({ application }) => application?.applicationId),
  );
  const rows = await rowsOf(jane);
  expect(rows.map(({ state }) => state)).toEqual(["accepted", "accepted"]);
  expect(new Set(rows.map(({ sent_id }) => sent_id)).size).toBe(2);
  expect(await left(jane)).toBe(23);
  // The repeat was the same call: the same key, id and body. The jobs go out at once, so either can be the first.
  const [arrived, ...later] = sentTo(jane);
  expect(later.filter(({ body }) => body.listingId === arrived?.body.listingId)).toEqual([arrived as SentCall]);
});

test("a repeat that overtakes the first call hears the same about every job", async () => {
  const jane = await readyPerson();
  jane.service.notReviewable.add("job_remote").add("job_data");
  const call = input(listings("job_austin", "job_remote", "job_berlin", "job_data"));
  jane.service.next("apply", ...Array.from({ length: 4 }, () => Bun.sleep(50)));
  const answers = await Promise.all([jane.api.apply(call), jane.api.apply(call)]);
  for (const { results } of answers) {
    expect(results.map((result) => result.ok || result.code)).toEqual([true, "not_reviewable", true, "not_reviewable"]);
  }
  const rows = await rowsOf(jane);
  expect(rows.filter(({ state }) => state === "accepted")).toHaveLength(2);
  expect(await left(jane)).toBe(23);
});

test("a job refused only when the call is repeated is not called on the way", async () => {
  const jane = await readyPerson();
  jane.service.notReviewable.add("job_remote");
  jane.service.next("apply", "lost_before");
  const call = input(listings("job_remote"));
  expect((await jane.api.apply(call)).results).toMatchObject([{ ok: true, application: { status: "sending" } }]);
  for (let again = 0; again < 2; again++) {
    expect((await jane.api.apply(call)).results).toMatchObject([{ ok: false, code: "not_reviewable" }]);
    expect(await left(jane)).toBe(25);
  }
});

test("a call that broke off is finished by the schedule", async () => {
  const jane = await readyPerson();
  jane.service.next("apply", refusal(503, "application_busy"));
  await jane.api.apply(input(listings("job_austin")));
  expect(await rowsOf(jane)).toMatchObject([{ state: "accepting", reads: 1 }]);
  await due(jane);
  jane.service.receive({ subject: "Come and meet us" });
  await db().query(
    `INSERT INTO sign_ins (email, code, expires_at) VALUES ('a', '', now()), ('b', '', now() + interval '1 minute')`,
  );
  await db().query(`INSERT INTO catalog VALUES ('a', '{}', now()), ('b', '{}', now() + interval '1 minute')`);
  const cron = (secret?: string) =>
    refreshRoute(
      new Request("https://aihawk.example.com/api/cron/refresh", {
        headers: secret ? { Authorization: `Bearer ${secret}` } : {},
      }),
      { params: Promise.resolve({}) },
    );
  expect([(await cron()).status, (await cron("wrong")).status]).toEqual([401, 401]);
  expect(await rowsOf(jane)).toMatchObject([{ state: "accepting" }]);
  const answer = await cron("a-secret-for-the-tests");
  expect([answer.status, await answer.json()]).toEqual([200, { read: 1 }]);
  await idle();
  expect((await db().query("SELECT 1 FROM inbox_messages WHERE person_id = $1", [jane.person.id])).rowCount).toBe(1);
  expect((await db().query("SELECT email FROM sign_ins")).rows).toEqual([{ email: "b" }]);
  expect((await db().query("SELECT 1 FROM catalog WHERE ends_at < now()")).rowCount).toBe(0);
  expect(await rowsOf(jane)).toMatchObject([{ state: "accepted" }]);
});

test("one job, two devices at the same moment: one application", async () => {
  const jane = await readyPerson();
  const calls = await Promise.all([
    jane.api.apply(input(listings("job_austin"))),
    jane.api.apply(input(listings("job_austin"))),
  ]);
  const results = calls.flatMap((call) => call.results);
  expect(results.map(({ ok }) => ok).sort()).toEqual([false, true]);
  const refused = results.find(({ ok }) => !ok);
  expect(refused).toMatchObject({ code: "already_applied" });
  expect(refused?.application?.applicationId).toBe(results.find(({ ok }) => ok)?.application?.applicationId as string);
  expect(await rowsOf(jane)).toHaveLength(1);
  expect(sentTo(jane)).toHaveLength(1);
});

test("a job applied to before is not sent again, by listing or by address", async () => {
  const jane = await readyPerson();
  const url = "https://jobs.example.com/job_austin";
  const first = await jane.api.apply(input([{ jobUrl: url }]));
  expect(first.results).toMatchObject([
    { ok: true, listingId: null, jobUrl: url, application: { listingId: "job_austin", title: "Backend Engineer" } },
  ]);
  const again = await jane.api.apply(input(listings("job_austin")));
  expect(again.results).toMatchObject([
    {
      ok: false,
      code: "already_applied",
      application: { applicationId: first.results[0]?.application?.applicationId },
    },
  ]);
  expect(sentTo(jane)).toHaveLength(1);
});

test("each job that cannot be applied to says why, and the others go", async () => {
  const jane = await readyPerson();
  jane.service.closed.add("job_berlin");
  jane.service.notReviewable.add("job_remote");
  const jobs = listings("job_berlin", "job_closed_door", "job_remote", "job_nowhere", "job_austin", "job_austin");
  const { results } = await jane.api.apply(input(jobs));
  expect(results.map((result) => (result.ok ? "ok" : result.code))).toEqual([
    "job_closed",
    "not_supported",
    "not_reviewable",
    "job_closed",
    "ok",
    "ok",
  ]);
  expect(await rowsOf(jane)).toHaveLength(1); // what was refused right away is in no list
  const without = await jane.api.apply(input(listings("job_remote"), { review: false }));
  expect(without.results).toMatchObject([{ ok: true }]);
});

test("when the applications run out the first jobs go, and with none left nothing begins", async () => {
  const jane = await readyPerson();
  await leave(jane, 2);
  const { results, applicationsLeft } = await jane.api.apply(
    input(listings("job_nowhere", "job_austin", "job_berlin", "job_remote", "job_data")),
  );
  expect(results.map((result) => result.ok || result.code)).toEqual([
    "job_closed",
    true,
    true,
    "no_applications_left",
    "no_applications_left",
  ]);
  expect(applicationsLeft).toEqual({ free: 0, paid: 0, total: 0 });
  expect(await rowsOf(jane)).toHaveLength(2);
  const calls = sentTo(jane).length;
  const none = jane.api.apply(input(listings("job_data")));
  await expect(none).rejects.toMatchObject({ status: 402, code: "no_applications_left" });
  expect(sentTo(jane)).toHaveLength(calls);
});

test("one person applies to 50 jobs in a minute and 200 in a day, refused ones too", async () => {
  const jane = await readyPerson();
  const john = await readyPerson("john.roe@example.com");
  const invented = () => Array.from({ length: 25 }, () => ({ jobUrl: `https://example.com/${randomUUID()}` }));
  jane.service.next("apply", ...Array.from({ length: 50 }, () => refusal(422, "unsupported_ats")));
  for (let time = 0; time < 2; time++) await jane.api.apply(input(invented()));
  expect(await left(jane)).toBe(25);
  await expect(jane.api.apply(input(listings("job_austin")))).rejects.toMatchObject({
    status: 429,
    code: "rate_limited",
    message: expect.stringMatching(/^You applied to many jobs in a short time\. Try again in \d+ seconds\.$/),
  });
  expect(sentTo(jane)).toHaveLength(50);
  expect((await john.api.apply(input(listings("job_austin")))).results).toMatchObject([{ ok: true }]);
  await db().query("DELETE FROM rate_limits WHERE key LIKE 'jobs_sent:%'"); // a minute later
  const call = input(listings("job_austin"));
  expect((await jane.api.apply(call)).results).toMatchObject([{ ok: true }]);
  await db().query("UPDATE rate_limits SET count = 200 WHERE key LIKE 'jobs_sent_today:%'");
  await expect(jane.api.apply(input(listings("job_data")))).rejects.toMatchObject({ status: 429 });
  expect((await jane.api.apply(call)).results).toMatchObject([{ ok: true }]); // the same call again sends nothing
});

test("a job that could not be looked up because everyone read too many goes all the same", async () => {
  const jane = await readyPerson();
  await db().query("TRUNCATE catalog");
  jane.service.next("job", refusal(429, "rate_limited"));
  expect((await jane.api.apply(input(listings("job_austin")))).results).toMatchObject([
    { ok: true, application: { title: "Backend Engineer" } }, // read again once it was accepted
  ]);
});

test("two calls at the same moment with one application left send one", async () => {
  const jane = await readyPerson();
  await leave(jane, 1);
  const calls = await Promise.all(
    ["job_austin", "job_berlin", "job_remote"].map((job) =>
      jane.api.apply(input(listings(job))).then(
        ({ results }) => results[0]?.ok,
        (error) => error.code,
      ),
    ),
  );
  expect(calls.sort()).toEqual(["no_applications_left", "no_applications_left", true]);
  expect(sentTo(jane)).toHaveLength(1);
  expect(await left(jane)).toBe(0);
});

test("a pack goes on where the free ones end", async () => {
  const jane = await readyPerson();
  await leave(jane, 1);
  await db().query(
    "INSERT INTO purchases (person_id, applications, amount_cents, status) VALUES ($1, 100, 600, 'paid')",
    [jane.person.id],
  );
  const { applicationsLeft } = await jane.api.apply(input(listings("job_austin", "job_berlin", "job_remote")));
  expect(applicationsLeft).toEqual({ free: 0, paid: 98, total: 98 });
});

test("trouble with our own account takes nothing, signs nobody out, and is told as ours", async () => {
  const refusals = [
    refusal(401, "invalid_api_key"),
    refusal(402, "credit_required"),
    refusal(402, "out_of_credits"),
    refusal(403, "forbidden"),
    refusal(429, "jobs_quota_exceeded"),
  ];
  for (const refused of refusals) {
    const jane = await readyPerson();
    jane.service.next("apply", refused, refused);
    const { results, applicationsLeft } = await jane.api.apply(input(listings("job_austin", "job_berlin")));
    const ours = { ok: false, code: "try_later", message: "AIHawk cannot do this right now. Try again later." };
    expect(results).toMatchObject([ours, ours]);
    expect(applicationsLeft.total).toBe(25);
    expect(await rowsOf(jane)).toEqual([]);
    expect(await publicApi.signedIn(jane.apiKey)).not.toBeNull();
  }
});

test("after an answer that was lost, trouble with our account says nothing about the application", async () => {
  const jane = await readyPerson();
  jane.service.next("apply", "lost_after", refusal(402, "credit_required"));
  await jane.api.apply(input(listings("job_austin")));
  for (const state of ["accepting", "accepted"]) {
    await due(jane);
    await refreshDue();
    expect([(await rowsOf(jane))[0].state, await left(jane)]).toEqual([state, 24]);
  }
});

test("a refusal about the person stops the batch, and gives back what was never sent too", async () => {
  const jane = await readyPerson();
  const unread = refusal(422, "invalid_resume");
  jane.service.next("apply", unread, unread, unread, unread);
  const { results } = await jane.api.apply(
    input(listings("job_austin", "job_berlin", "job_remote", "job_data", "job_old")),
  );
  expect(results.map((result) => !result.ok && result.code)).toEqual(Array(5).fill("refused"));
  expect(sentTo(jane)).toHaveLength(4);
  expect([await left(jane), await rowsOf(jane)]).toEqual([25, []]);
});

test("an incomplete profile is refused before anything is sent", async () => {
  const nobody = await signedInPerson();
  const call = nobody.api.apply(input(listings("job_austin")));
  await expect(call).rejects.toMatchObject({
    status: 409,
    code: "profile_incomplete",
    message: "Before you apply, add your resume and your details.",
    extra: { missing: ["resume", "details"] satisfies Profile["ready"]["missing"] },
  });
  expect(sentTo(nobody)).toEqual([]);
});

test("refused only after the person left: it stays in the list, says why, and the job is free again", async () => {
  const jane = await readyPerson();
  jane.service.next("apply", "lost_before", refusal(422, "site_paused"));
  await jane.api.apply(input(listings("job_austin")));
  await due(jane);
  await refreshDue({ personId: jane.person.id });
  const { applications } = await jane.api.applications({});
  expect(applications).toMatchObject([
    { status: "failed", charged: false, failure: { reason: "site_paused", canRetry: true } },
  ]);
  expect(await left(jane)).toBe(25);
  await refreshDue({ personId: jane.person.id });
  expect(await left(jane)).toBe(25);
  expect((await jane.api.apply(input(listings("job_austin")))).results).toMatchObject([{ ok: true }]);
});

test("the resume that was sent is the one of that day, and no copy stays once it is taken", async () => {
  const jane = await readyPerson();
  jane.service.next("apply", "lost_before");
  await jane.api.apply(input(listings("job_austin")));
  const other = inventedPdf(["Jane Doe", "jane.doe@example.com", "Another resume, written the day after. ".repeat(4)]);
  await jane.api.putResume({ bytes: other, fileName: "new.pdf" });
  const versions = async () =>
    (await db().query("SELECT file_name FROM resume_versions WHERE person_id = $1", [jane.person.id])).rows;
  expect(await versions()).toHaveLength(2);
  await due(jane);
  await refreshDue();
  const [first, second] = sentTo(jane).map(({ body }) => body.candidate.resumeBase64);
  expect(second).toBeUndefined();
  expect(first).toBe(Buffer.from(inventedPdf()).toString("base64"));
  expect(await versions()).toEqual([{ file_name: "new.pdf" }]);
});

test("an approved resume for the job goes instead of the usual one, with what it says in fields", async () => {
  const jane = await readyPerson();
  const tailored = { bytes: inventedPdf(["Jane Doe", "Made for Harborlight"]), fileName: "Jane-Doe-Harborlight.pdf" };
  const approved = spyOn(resumes, "approvedResumeFor").mockImplementation(async (_, listingId) =>
    listingId === "job_austin" ? tailored : null,
  );
  const structured = spyOn(resumes, "structuredFor").mockResolvedValue({
    skills: ["Go"],
    links: { github: "https://github.com/jane-doe-example" },
  });
  await jane.api.apply(input(listings("job_austin", "job_berlin")));
  approved.mockRestore();
  structured.mockRestore();
  const bodies = new Map(sentTo(jane).map(({ body }) => [body.listingId, body.candidate]));
  expect(bodies.get("job_austin")?.resumeBase64).toBe(Buffer.from(tailored.bytes).toString("base64"));
  expect(bodies.get("job_berlin")?.resumeBase64).toBe(Buffer.from(inventedPdf()).toString("base64"));
  expect(bodies.get("job_austin")).toMatchObject({
    skills: ["Go"],
    links: { github: "https://github.com/jane-doe-example" },
  });
  expect((await rowsOf(jane)).map((row) => [row.tailored, row.resume_file_name]).sort()).toEqual([
    [false, "Jane-Doe.pdf"],
    [true, "Jane-Doe-Harborlight.pdf"],
  ]);
});
