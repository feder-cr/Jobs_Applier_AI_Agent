import { afterEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import type { ApplicationStatus } from "../../contract/schema";
import { readLeft } from "../balance";
import { db } from "../db";
import { idle } from "../later";
import { inventedForm, inventedJob, readyPerson, refusal, type SignedInPerson, testServer } from "../testing";
import type { SubmissionProof } from "../tsenta/client";
import { applyEvent, readEvent, refreshDue } from "./refresh";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
afterEach(async () => {
  await idle();
  out.mockClear();
});

/** Applies to a job and returns our id of the application and the API's. */
async function applied({ api, person }: SignedInPerson, listingId = "job_austin", review = true) {
  const { results } = await api.apply({ requestId: randomUUID(), review, jobs: [{ listingId }] });
  const id = results[0]?.application?.applicationId as string;
  const { rows } = await db().query("SELECT sent_id FROM applications WHERE id = $1 AND person_id = $2", [
    id,
    person.id,
  ]);
  return { id, sentId: rows[0].sent_id as string };
}
const makeDue = (id: string) => db().query("UPDATE applications SET next_read_at = now() WHERE id = $1", [id]);
async function readNow(id: string) {
  await idle(); // a look before this reads in the background, and could take the row
  await makeDue(id);
  await refreshDue();
}
const waitOf = async (id: string) =>
  Number(
    (await db().query("SELECT extract(epoch FROM next_read_at - now()) AS wait FROM applications WHERE id = $1", [id]))
      .rows[0].wait ?? Number.NaN,
  );

test("from sending to sent, with what was sent at the end", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  const status = async () => (await jane.api.application(id)).status;
  expect(await status()).toBe("sending");

  const { reviewId, expiresAt } = jane.service.askReview(sentId);
  await readNow(id);
  const waiting = await jane.api.application(id);
  expect(waiting).toMatchObject({ status: "needs_review", questionCount: 1, reviewExpiresAt: expiresAt, answers: [] });
  expect(await waitOf(id)).toBeGreaterThan(1700);

  await jane.api.approve(id, { reviewId, edits: [{ fieldId: "weekends", value: "1" }] });
  jane.service.submit(sentId);
  await readNow(id);
  const sent = await jane.api.application(id);
  expect(sent).toMatchObject({ status: "sent", confirmed: true, charged: true, failure: null, questionCount: 0 });
  expect(sent.sentAt).not.toBeNull();
  expect(sent.answers).toEqual([
    { label: "First name", value: "Jane" },
    { label: "Email", value: "jane.doe@example.com" },
    { label: "Resume", value: "Jane-Doe.pdf" },
    { label: "Portfolio", value: "portfolio.pdf" },
    { label: "Can you work on weekends?", value: "Yes" },
  ]);
  expect(await waitOf(id)).toBeNaN(); // nothing more to read
  const { rows } = await db().query("SELECT event, answers FROM applications WHERE id = $1", [id]);
  expect(rows[0].answers.includes("weekends")).toBe(false);
  expect((await db().query("SELECT 1 FROM review_drafts WHERE application_id = $1", [id])).rowCount).toBe(0);
});

test("sent without a confirmation is sent, and says that nobody confirmed it", async () => {
  const jane = await readyPerson();
  const proofs: [SubmissionProof, boolean][] = [
    ["none", false],
    ["not_recorded", false],
    ["email", true],
  ];
  for (const [proof, confirmed] of proofs) {
    jane.service.jobs.push(inventedJob({ listingId: `job_${proof}` }));
    const { id, sentId } = await applied(jane, `job_${proof}`, false);
    jane.service.submit(sentId, proof);
    await readNow(id);
    expect(await jane.api.application(id)).toMatchObject({ status: "sent", confirmed });
  }
});

test("one that failed frees the job, and one that may have arrived never does", async () => {
  const jane = await readyPerson();
  const failed = await applied(jane, "job_austin");
  const unsure = await applied(jane, "job_berlin");
  jane.service.fail(failed.sentId, "site_unavailable", true);
  jane.service.fail(unsure.sentId, "outcome_unconfirmed");
  await readNow(failed.id);
  await readNow(unsure.id);
  expect(await jane.api.application(failed.id)).toMatchObject({
    status: "failed",
    charged: false,
    failure: { reason: "site_unavailable", canRetry: true },
  });
  expect(await jane.api.application(unsure.id)).toMatchObject({
    status: "not_confirmed",
    failure: { reason: "outcome_unconfirmed", canRetry: false },
  });
  const again = await jane.api.apply({
    requestId: randomUUID(),
    jobs: [{ listingId: "job_austin" }, { listingId: "job_berlin" }],
  });
  expect(again.results).toMatchObject([{ ok: true }, { ok: false, code: "already_applied" }]);
});

test("what failed is given back once, however often and by however many it is heard", async () => {
  const jane = await readyPerson();
  const left = async () => (await readLeft(jane.person.id)).total;
  const again = async (work: () => Promise<unknown>) => void (await Promise.all([work(), work(), work()]));

  const failed = await applied(jane, "job_austin");
  expect(await left()).toBe(24);
  jane.service.fail(failed.sentId, "site_unavailable");
  const event = await jane.service.application(failed.sentId);
  await again(() => applyEvent(jane.person.id, failed.id, event));
  // Told anew by the API, as another event about the same end.
  const occurredAt = new Date(Date.now() + 60_000).toISOString();
  await again(() => applyEvent(jane.person.id, failed.id, { ...event, eventId: "again", occurredAt }));
  expect(await left()).toBe(25);

  const sent = await applied(jane, "job_remote");
  jane.service.submit(sent.sentId);
  await readNow(sent.id);
  expect(await left()).toBe(24);

  const rejected = await applied(jane, "job_data");
  await jane.api.reject(rejected.id, jane.service.askReview(rejected.sentId).reviewId);
  expect(await left()).toBe(24);
  await readNow(rejected.id);
  await readNow(rejected.id);
  expect(await left()).toBe(24);

  const gone = await applied(jane, "job_austin");
  const underWay = await applied(jane, "job_old");
  jane.service.askReview(gone.sentId);
  await readNow(gone.id);
  expect(await left()).toBe(22);
  await jane.service.deleteMember();
  await again(() => readEvent(jane.person.id, gone.id, gone.sentId));
  await again(() => readEvent(jane.person.id, underWay.id, underWay.sentId));
  await again(() => readEvent(jane.person.id, rejected.id, rejected.sentId));
  expect(await left()).toBe(23); // the one under way may have arrived
});

test("a late word from before never replaces a newer one", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  const before = await jane.service.application(sentId);
  jane.service.askReview(sentId);
  expect(await applyEvent(jane.person.id, id, await jane.service.application(sentId))).toBe(true);
  expect(await applyEvent(jane.person.id, id, before)).toBe(false);
  expect(await applyEvent(jane.person.id, id, await jane.service.application(sentId))).toBe(false);
  expect((await jane.api.application(id)).status).toBe("needs_review");
});

test("two readers at the same time never read the same application twice", async () => {
  const jane = await readyPerson();
  const ids = [];
  for (const listingId of ["job_austin", "job_berlin", "job_remote", "job_data", "job_old"]) {
    ids.push((await applied(jane, listingId)).id);
  }
  await Promise.all(ids.map(makeDue));
  const before = jane.service.made("application").length;
  const read = await Promise.all([refreshDue(), refreshDue({ personId: jane.person.id }), refreshDue()]);
  expect(read.reduce((sum, one) => sum + one)).toBe(5);
  expect(jane.service.made("application")).toHaveLength(before + 5);
});

test("while nothing happens it is read less and less often", async () => {
  const jane = await readyPerson();
  const { id } = await applied(jane);
  const waits = [];
  for (let count = 0; count < 12; count++) {
    await readNow(id);
    waits.push(Math.round(await waitOf(id)));
  }
  expect([waits[0], waits.at(-1)]).toEqual([5, 30]);
  expect(waits).toEqual(waits.toSorted((a, b) => a - b));
});

test("a read that fails is tried again in a minute, and does not hold up the others", async () => {
  const jane = await readyPerson();
  const john = await readyPerson("john.roe@example.com");
  const [one, other] = [await applied(jane), await applied(john)];
  jane.service.next("application", "lost_before");
  john.service.askReview(other.sentId);
  await Promise.all([makeDue(one.id), makeDue(other.id)]);
  await refreshDue();
  expect(await waitOf(one.id)).toBeGreaterThan(50);
  expect((await john.api.application(other.id)).status).toBe("needs_review");
});

test("one answer that does not come holds up nobody else's application", async () => {
  const jane = await readyPerson();
  const john = await readyPerson("john.roe@example.com");
  const stuck = await applied(jane);
  await db().query(
    "INSERT INTO purchases (person_id, applications, amount_cents, status) VALUES ($1, 100, 600, 'paid')",
    [john.person.id],
  );
  const jobs = Array.from({ length: 50 }, (_, at) => ({ listingId: `job_many_${at}` }));
  john.service.jobs.push(...jobs.map(inventedJob));
  for (const start of [0, 25]) await john.api.apply({ requestId: randomUUID(), jobs: jobs.slice(start, start + 25) });
  await db().query("UPDATE applications SET next_read_at = now() WHERE person_id = $1", [john.person.id]);
  await db().query("UPDATE applications SET next_read_at = now() - interval '1 hour' WHERE id = $1", [stuck.id]);
  let answer = () => {};
  jane.service.next("application", new Promise<void>((resolve) => (answer = resolve)));
  const reading = refreshDue({ until: Date.now() + 2000 });
  const read = () => new Set(john.service.made("application")).size;
  for (const start = Date.now(); read() < 50 && Date.now() - start < 1500; ) await Bun.sleep(10);
  expect(read()).toBe(50);
  answer();
  expect(await reading).toBe(51);
});

test("an answer that says nothing of the application does not end it", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  jane.service.next("application", refusal(404, "not_found"));
  await readNow(id);
  expect(await jane.api.application(id)).toMatchObject({ status: "sending", failure: null });
  expect(await waitOf(id)).toBeGreaterThan(50);
  jane.service.submit(sentId);
  await readNow(id);
  expect(await jane.api.application(id)).toMatchObject({ status: "sent", charged: true });
});

test("of those the API does not know any more, only one that waited for the person can be tried again", async () => {
  const jane = await readyPerson();
  const waited = await applied(jane, "job_austin");
  const underWay = await applied(jane, "job_berlin");
  const rejected = await applied(jane, "job_remote");
  jane.service.askReview(waited.sentId);
  await readNow(waited.id);
  await jane.api.reject(rejected.id, jane.service.askReview(rejected.sentId).reviewId);
  await jane.service.deleteMember();
  for (const { id } of [waited, underWay, rejected]) {
    await readNow(id);
    expect(await waitOf(id)).toBeNaN();
  }
  expect(await jane.api.application(waited.id)).toMatchObject({
    status: "failed",
    charged: false,
    failure: { reason: "application_deleted", canRetry: true },
  });
  expect(await jane.api.application(underWay.id)).toMatchObject({
    status: "not_confirmed",
    charged: null,
    failure: { reason: "outcome_unconfirmed", canRetry: false },
  });
  expect(await jane.api.application(rejected.id)).toMatchObject({
    status: "failed",
    charged: false,
    failure: { reason: "review_rejected" },
  });
  const jobs = [{ listingId: "job_austin" }, { listingId: "job_berlin" }];
  const again = await jane.api.apply({ requestId: randomUUID(), jobs });
  expect(again.results).toMatchObject([{ ok: true }, { ok: false, code: "already_applied" }]);
});

test("a status newer than this file is under way until a known one follows", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  const paused = { ...(await jane.service.application(sentId)), eventId: "paused", status: "PAUSED" as "QUEUED" };
  expect(await applyEvent(jane.person.id, id, { ...paused, occurredAt: new Date().toISOString() })).toBe(true);
  expect((await jane.api.application(id)).status).toBe("sending");
  jane.service.askReview(sentId);
  await readNow(id);
  expect((await jane.api.application(id)).status).toBe("needs_review");
});

test("looking at the list brings it up to date for the next look", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  jane.service.askReview(sentId);
  await makeDue(id);
  const first = await jane.api.applications({});
  expect(first).toMatchObject({ applications: [{ status: "sending" }], counts: { sending: 1, waiting: 0 } });
  await idle();
  const second = await jane.api.applications({});
  expect(second).toMatchObject({ applications: [{ status: "needs_review" }], counts: { sending: 0, waiting: 1 } });
});

test("the list goes newest first, page by page, by status, and shows nobody else's", async () => {
  const jane = await readyPerson();
  const john = await readyPerson("john.roe@example.com");
  const ids: string[] = [];
  for (const listingId of ["job_austin", "job_berlin", "job_remote"]) ids.unshift((await applied(jane, listingId)).id);
  const { id: johns } = await applied(john);
  const first = await jane.api.applications({ limit: 2 });
  const second = await jane.api.applications({ limit: 2, cursor: first.nextCursor ?? "" });
  expect([...first.applications, ...second.applications].map(({ applicationId }) => applicationId)).toEqual(ids);
  expect(second.nextCursor).toBeNull();
  const by = async (status: ApplicationStatus) => (await jane.api.applications({ status })).applications.length;
  expect([await by("sending"), await by("sent")]).toEqual([3, 0]);
  for (const id of [johns, "not-an-id"]) {
    await expect(jane.api.application(id)).rejects.toMatchObject({ status: 404, code: "application_not_found" });
    await expect(jane.api.review(id)).rejects.toMatchObject({ status: 404 });
    await expect(jane.api.approve(id, { reviewId: "x", edits: [] })).rejects.toMatchObject({ status: 404 });
  }
});

test("open questions are answered all at once, in the way each is asked", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane, "job_austin", false);
  await expect(jane.api.answer(id, { answers: [{ questionId: "notice", value: "Two weeks" }] })).rejects.toMatchObject({
    status: 409,
    code: "not_waiting",
  });
  const yesNo = [
    { label: "Yes", value: "7301" },
    { label: "No", value: "7302" },
  ];
  jane.service.askQuestions(sentId, [
    { questionId: "notice", label: "Notice\u0007 period", kind: "text", section: "Availability" },
    { questionId: "shift", label: "Can you work shifts?", kind: "radio", options: ["7301", "7302"], choices: yesNo },
    { questionId: "offices", label: "Which offices?", kind: "checkbox", options: ["nyc", "austin"] },
  ]);
  await readNow(id);
  const { questions, status, questionCount } = await jane.api.application(id);
  expect([status, questionCount]).toEqual(["needs_answers", 3]);
  expect(questions).toEqual([
    { questionId: "notice", label: "Notice period", kind: "text", choices: null, context: "Availability" },
    { questionId: "shift", label: "Can you work shifts?", kind: "yes_no", choices: yesNo, context: null },
    {
      questionId: "offices",
      label: "Which offices?",
      kind: "choices",
      choices: [
        { label: "nyc", value: "nyc" },
        { label: "austin", value: "austin" },
      ],
      context: null,
    },
  ]);
  const notice = { questionId: "notice", value: "Two weeks" };
  const shift = { questionId: "shift", value: "7301" };
  const offices = { questionId: "offices", value: ["nyc", "austin"] };
  const wrong: [answers: { questionId: string; value: string | string[] }[], questionId: string][] = [
    [[notice, shift], "offices"],
    [[notice, { ...shift, value: "Yes" }, offices], "shift"],
    [[{ ...notice, value: " " }, shift, offices], "notice"],
    [[notice, shift, offices, { questionId: "gone", value: "x" }], "gone"],
    [[{ ...notice, value: ["a", "b"] }, shift, offices], "notice"],
  ];
  for (const [answers, questionId] of wrong) {
    await expect(jane.api.answer(id, { answers })).rejects.toMatchObject({
      status: 422,
      code: "invalid_answer",
      extra: { questionId },
    });
  }
  expect(jane.service.made("answer")).toEqual([]);
  expect(await jane.api.answer(id, { answers: [notice, shift, offices] })).toMatchObject({ status: "sending" });
  expect(jane.service.made("answer")).toMatchObject([{ answers: [notice, shift, offices] }]);
});

test("answers whose fate is unknown are looked up and never sent twice", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane, "job_austin", false);
  jane.service.askQuestions(sentId, [{ questionId: "notice", label: "Notice period" }]);
  const answers = [{ questionId: "notice", value: "Two weeks" }];
  jane.service.next("answer", "lost_before", "lost_after");
  await expect(jane.api.answer(id, { answers })).rejects.toMatchObject({ status: 503, code: "unknown_outcome" });
  expect(await jane.api.answer(id, { answers })).toMatchObject({ status: "sending" });
  expect(jane.service.made("answer")).toHaveLength(1);
});

test("words the form only shows, and what was left empty, are no answers", async () => {
  const jane = await readyPerson();
  const { id, sentId } = await applied(jane);
  jane.service.askReview(sentId, [
    ...inventedForm(),
    {
      fieldId: "x",
      label: "Read\u001b[2J this",
      kind: "display",
      value: null,
      required: false,
      editable: false,
      needsAnswer: false,
    },
  ]);
  jane.service.submit(sentId);
  await readNow(id);
  const { answers } = await jane.api.application(id);
  expect(answers.map(({ label }) => label)).not.toContain("Read[2J this");
  expect(answers).toHaveLength(4); // an empty answer is no answer
});
