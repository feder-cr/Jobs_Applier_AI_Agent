// The fake stands for the API in every other test, so its own rules are checked here against the documentation.
import { beforeEach, expect, test } from "bun:test";
import { randomUUID } from "node:crypto";
import type { ApplicationBody } from "./client";
import { FakeService, refusal } from "./fake";

const candidate = { firstName: "Jane", lastName: "Doe", email: "jane.doe@example.com", phone: "+1 312 555 0123" };
let service: FakeService;
beforeEach(() => {
  service = new FakeService();
});
const apply = (body: Partial<ApplicationBody> = {}, idempotencyKey: string = randomUUID()) =>
  service.apply(
    { listingId: "job_austin", candidate, reviewBeforeSubmit: true, ...body },
    { idempotencyKey, requestId: randomUUID() },
  );
const answer = [{ fieldId: "weekends", value: "1" }];

test("a search takes words of a title, places and pages", async () => {
  const ids = async (query: Parameters<FakeService["searchJobs"]>[0]) =>
    (await service.searchJobs(query)).jobs.map(({ listingId }) => listingId);
  expect(await ids({ q: "backend engineer", country: "DE" })).toEqual(["job_berlin"]);
  expect(await ids({ q: "engineer", workplaceType: "REMOTE" })).toEqual(["job_remote"]);
  expect(await ids({ q: "engineer", canApply: true })).toEqual(["job_austin", "job_berlin", "job_remote"]);
  expect(await ids({ q: "engineer", postedWithinDays: 30 })).toContain("job_old");
  const first = await service.searchJobs({ q: "engineer", limit: 2 });
  const cursor = first.pagination.nextCursor ?? "";
  expect(await ids({ q: "engineer", limit: 2, cursor })).toEqual(["job_remote", "job_closed_door"]);
  await expect(service.searchJobs({ q: "nurse", cursor })).rejects.toMatchObject({ code: "invalid_cursor" });
  await expect(service.searchJobs({ country: "US" })).rejects.toMatchObject({ code: "invalid_input" });
});

test("a repeated call is the same application, and another one for the job is refused until it failed", async () => {
  const key = randomUUID();
  const { applicationId } = await apply({}, key);
  expect(await apply({}, key)).toMatchObject({ applicationId, status: "QUEUED" });
  await expect(apply({ reviewBeforeSubmit: false }, key)).rejects.toMatchObject({ code: "idempotency_conflict" });
  await expect(apply()).rejects.toMatchObject({ status: 409, code: "already_applied" });
  service.fail(applicationId, "site_unavailable", true);
  const second = await apply();
  service.fail(second.applicationId, "outcome_unconfirmed");
  await expect(apply()).rejects.toMatchObject({ code: "already_applied" });
});

test("a review: open question, wrong edits, approval, another form, sent", async () => {
  const { applicationId } = await apply();
  const { reviewId } = service.askReview(applicationId);
  const approve = (id: string, edits = answer) =>
    service.review(applicationId, { reviewId: id, decision: "approve", edits });
  await expect(approve(reviewId, [])).rejects.toMatchObject({ code: "missing_fields", missingFields: ["weekends"] });
  await expect(approve(reviewId, [{ fieldId: "weekends", value: "maybe" }])).rejects.toMatchObject({
    code: "invalid_edit",
  });
  await expect(approve(reviewId, [...answer, { fieldId: "email", value: "x" }])).rejects.toMatchObject({
    missingFields: ["email"],
  });
  const changed = service.askReview(applicationId);
  await expect(approve(reviewId)).rejects.toMatchObject({ code: "review_outdated" });
  expect(await approve(changed.reviewId)).toEqual({ applicationId, status: "SUBMITTING" });
  await expect(approve(changed.reviewId)).rejects.toMatchObject({ code: "not_awaiting_review" });
  service.submit(applicationId);
  expect(await service.application(applicationId)).toMatchObject({
    status: "SUBMITTED",
    submission: { proof: "confirmation_page" },
  });
});

test("a rejection and a failure give the application back", async () => {
  const { applicationId } = await apply();
  const { reviewId } = service.askReview(applicationId);
  await service.review(applicationId, { reviewId, decision: "reject" });
  expect(await service.application(applicationId)).toMatchObject({
    status: "FAILED",
    refunded: true,
    failure: { reason: "review_rejected" },
  });
});

test("questions take all their answers, from their options", async () => {
  const { applicationId } = await apply({ reviewBeforeSubmit: false });
  service.askQuestions(applicationId, [
    { questionId: "q1", label: "Shift?", options: ["day", "night"], kind: "radio" },
    { questionId: "q2", label: "Why us?" },
  ]);
  const send = (answers: { questionId: string; value: string }[]) => service.answer(applicationId, answers);
  const why = { questionId: "q2", value: "Good bread." };
  await expect(send([why])).rejects.toMatchObject({ code: "missing_fields", missingFields: ["q1"] });
  await expect(send([why, { questionId: "q1", value: "dawn" }])).rejects.toMatchObject({ code: "invalid_answer" });
  expect((await send([why, { questionId: "q1", value: "day" }])).status).toBe("SUBMITTING");
  await expect(send([why])).rejects.toMatchObject({ code: "not_awaiting_answers" });
});

test("jobs that cannot be applied to are refused", async () => {
  service.closed.add("job_austin");
  service.notReviewable.add("job_berlin");
  await expect(apply()).rejects.toMatchObject({ status: 410, code: "job_closed" });
  await expect(service.job("job_austin")).rejects.toMatchObject({ status: 404, code: "job_not_found" });
  await expect(apply({ listingId: "job_closed_door" })).rejects.toMatchObject({ code: "unsupported_listing" });
  await expect(apply({ listingId: "job_berlin" })).rejects.toMatchObject({ code: "review_unsupported" });
  await apply({ listingId: "job_berlin", reviewBeforeSubmit: false });
});

test("mishaps: a refusal, a call that never arrived, and an answer that was lost", async () => {
  const key = randomUUID();
  service.next("apply", refusal(429, "rate_limited", { retryAfter: 7 }), "lost_before", "lost_after");
  await expect(apply({}, key)).rejects.toMatchObject({ status: 429, retryAfter: 7 });
  await expect(apply({}, key)).rejects.toThrow("refused");
  await expect(apply({}, key)).rejects.toThrow("reset");
  await apply({}, key); // the same one: another for this job is refused
  expect(service.made("apply")).toHaveLength(3);
});

test("the mail of everyone is one list, and a message opens for its person alone", async () => {
  const john = new FakeService(undefined, service.mail);
  expect(await service.createInbox({ firstName: "Jane" })).toBe("jane@inbox.example.com");
  service.receive({ subject: "First" });
  const second = john.receive({ subject: "Second", text: "Hello John" });
  const page = await service.mail.read(null);
  expect(page).toMatchObject({
    messages: [
      { subject: "First", to: "jane@inbox.example.com", personId: service.personId },
      { subject: "Second", personId: john.personId },
    ],
    hasMore: false,
  });
  expect(page.messages[0]).not.toHaveProperty("text");
  expect((await service.mail.read(page.nextCursor)).messages).toEqual([]);
  expect((await john.message(second.messageId)).text).toBe("Hello John");
  await expect(service.message(second.messageId)).rejects.toMatchObject({ code: "message_not_found" });
  await service.deleteMember();
  expect((await service.mail.read(null)).messages).toMatchObject([{ subject: "Second" }]);
});
