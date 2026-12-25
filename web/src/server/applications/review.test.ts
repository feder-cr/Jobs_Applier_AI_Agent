import { afterEach, beforeEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import * as ai from "../ai";
import { db } from "../db";
import { idle } from "../later";
import { inventedForm, readyPerson, refusal, type SignedInPerson, testServer } from "../testing";
import type { ReviewField } from "../tsenta/client";
import { refreshDue } from "./refresh";
import { lookAgainAfter } from "./review";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
beforeEach(() => lookAgainAfter.splice(0, 3, 1, 1, 1));
afterEach(async () => {
  await idle();
  out.mockClear();
});

const YES = { fieldId: "weekends", value: "1" };

async function waiting(person?: SignedInPerson, fields?: ReviewField[]) {
  const jane = person ?? (await readyPerson());
  const { results } = await jane.api.apply({ requestId: randomUUID(), jobs: [{ listingId: "job_austin" }] });
  const id = results[0]?.application?.applicationId as string;
  const { rows } = await db().query("SELECT sent_id FROM applications WHERE id = $1", [id]);
  const sentId = rows[0].sent_id as string;
  const { reviewId } = jane.service.askReview(sentId, fields);
  return { ...jane, id, sentId, reviewId };
}
type Waiting = Awaited<ReturnType<typeof waiting>>;
/** The approvals and rejections that arrived. */
const decisions = ({ service }: SignedInPerson) => service.made("review") as { decision: string; edits?: unknown }[];
const outcomes = async (id: string) =>
  (
    await db().query(
      "SELECT decision, outcome, code FROM review_decisions WHERE application_id = $1 ORDER BY created_at",
      [id],
    )
  ).rows;

test("the form is read fresh, with what goes along beside it", async () => {
  const { api, id, reviewId } = await waiting();
  const review = await api.review(id);
  expect(review.application).toMatchObject({ status: "needs_review", questionCount: 1 });
  expect(review.reviewId).toBe(reviewId);
  expect(review.edits).toEqual([]);
  expect(review.sentWithIt).toEqual({
    name: "Jane Doe",
    email: "jane@inbox.example.com",
    phone: "+1 312 555 0123",
    place: "60616, United States",
    resumeFileName: "Jane-Doe.pdf",
    tailored: false,
  });
  expect(review.fields.map(({ fieldId }) => fieldId)).toEqual([
    "first_name",
    "email",
    "resume",
    "portfolio",
    "weekends",
  ]);
  expect(review.fields.at(-1)).toEqual({
    fieldId: "weekends",
    section: "Questions",
    label: "Can you work on weekends?",
    kind: "radio",
    value: null,
    shown: null,
    options: [
      { label: "Yes", value: "1" },
      { label: "No", value: "0" },
    ],
    required: true,
    editable: true,
    needsAnswer: true,
    fileName: null,
    removable: false,
    links: [],
    draft: null,
  });
});

test("an employer's words cannot move a terminal, and only https links are links", async () => {
  const { api, id } = await waiting(undefined, [
    {
      fieldId: "terms",
      label: "I agree\u001b[2J\u202e to the terms",
      kind: "checkbox",
      value: null,
      displayValue: ["One\u0000", "Two"],
      required: true,
      editable: true,
      needsAnswer: true,
      links: [
        { label: "Terms", url: "https://example.com/terms" },
        { label: "Run", url: "javascript:alert(1)" },
        { label: "Plain", url: "http://example.com" },
      ],
    },
  ]);
  const [field] = (await api.review(id)).fields;
  expect(field).toMatchObject({
    label: "I agree[2J to the terms",
    shown: "One, Two",
    links: [{ label: "Terms", url: "https://example.com/terms" }],
  });
});

test("approving sends only what was changed, once, and pressing again does nothing", async () => {
  const jane = await waiting();
  const { api, id, reviewId } = jane;
  const edits = [{ fieldId: "first_name", value: "Jane" }, YES, { fieldId: "portfolio", value: null }];
  expect(await api.approve(id, { reviewId, edits })).toMatchObject({ status: "sending", questionCount: 0 });
  expect(decisions(jane)).toMatchObject([
    { reviewId, decision: "approve", edits: [YES, { fieldId: "portfolio", value: null }] },
  ]);
  const again = api.approve(id, { reviewId, edits });
  await expect(again).rejects.toMatchObject({ status: 409, code: "not_waiting" });
  expect(decisions(jane)).toHaveLength(1);
  const [kept] = (await db().query("SELECT * FROM review_decisions WHERE application_id = $1", [id])).rows;
  expect(kept).toMatchObject({ review_id: reviewId, outcome: "made", key_id: jane.person.keyId });
  expect(kept.content.includes("weekends")).toBe(false);
  // What was approved can be read from the moment it is on its way.
  expect((await api.application(id)).answers.map(({ value }) => value)).toEqual([
    "Jane",
    "jane.doe@example.com",
    "Jane-Doe.pdf",
    "Yes",
  ]);
});

test("two devices at the same moment: one approval", async () => {
  const jane = await waiting();
  const { api, id, reviewId } = jane;
  const both = await Promise.allSettled([
    api.approve(id, { reviewId, edits: [YES] }),
    api.approve(id, { reviewId, edits: [YES] }),
    api.reject(id, reviewId),
  ]);
  expect(both.filter(({ status }) => status === "fulfilled")).toHaveLength(1);
  for (const one of both) {
    if (one.status === "rejected") expect(["already_deciding", "not_waiting"]).toContain(one.reason.code);
  }
  expect(decisions(jane)).toHaveLength(1);
});

test("a form the person did not read is never approved", async () => {
  const jane = await waiting();
  const { api, service, id, sentId, reviewId } = jane;
  await expect(api.approve(id, { reviewId: "another", edits: [YES] })).rejects.toMatchObject({ code: "form_changed" });
  service.askReview(sentId);
  for (const decide of [() => api.approve(id, { reviewId, edits: [YES] }), () => api.reject(id, reviewId)]) {
    await expect(decide()).rejects.toMatchObject({ status: 409, code: "form_changed" });
  }
  expect(decisions(jane)).toEqual([]);
});

test("open questions keep it from being sent, and the answers given so far are kept", async () => {
  const jane = await waiting();
  const { api, id, reviewId } = jane;
  const edits = [{ fieldId: "first_name", value: "Janet" }];
  await expect(api.approve(id, { reviewId, edits })).rejects.toMatchObject({
    status: 422,
    code: "fix_answers",
    extra: { problems: [{ fieldId: "weekends", message: "This still needs an answer." }] },
  });
  expect(decisions(jane)).toEqual([]);
  expect((await api.review(id)).edits).toEqual(edits);
});

test("an approval with mistakes names every one, and the API is not asked", async () => {
  const { api, service, id, reviewId } = await waiting();
  const edits = [
    { fieldId: "first_name", value: " " },
    { fieldId: "email", value: "other@example.com" },
    { fieldId: "resume", value: null },
    { fieldId: "weekends", value: "maybe" },
    { fieldId: "gone", value: "x" },
  ];
  const refused = await api.approve(id, { reviewId, edits }).catch((error) => error);
  expect(refused).toMatchObject({ status: 422, code: "fix_answers" });
  const problems = refused.extra.problems as { fieldId: string; message: string }[];
  expect(Object.fromEntries(problems.map(({ fieldId, message }) => [fieldId, message]))).toEqual({
    first_name: "This still needs an answer.",
    email: "This cannot be changed here.",
    weekends: "Choose one of the answers listed.",
    gone: "This question is not on the form any more.",
  });
  expect(service.made("review")).toEqual([]);
});

test("answers the employer refuses can be fixed and sent", async () => {
  const jane = await waiting();
  const { api, service, id, reviewId } = jane;
  service.next("review", refusal(422, "invalid_edit", { missingFields: ["weekends"] }));
  await expect(api.approve(id, { reviewId, edits: [YES] })).rejects.toMatchObject({
    status: 422,
    code: "fix_answers",
    extra: { problems: [{ fieldId: "weekends", message: "The company's form does not take this answer." }] },
  });
  expect(await api.approve(id, { reviewId, edits: [YES] })).toMatchObject({ status: "sending" });
  expect(await outcomes(id)).toEqual([
    { decision: "approve", outcome: "refused", code: "invalid_edit" },
    { decision: "approve", outcome: "made", code: null },
  ]);
});

test("a busy API took nothing, so the person can press again", async () => {
  const { api, service, id, reviewId } = await waiting();
  service.next("review", refusal(503, "cannot_resume_application"));
  await expect(api.approve(id, { reviewId, edits: [YES] })).rejects.toMatchObject({ status: 503, code: "unavailable" });
  service.next("review", refusal(402, "credit_required"));
  await expect(api.approve(id, { reviewId, edits: [YES] })).rejects.toMatchObject({
    status: 503,
    message: "AIHawk cannot do this right now. Try again later.",
  });
  expect(await api.approve(id, { reviewId, edits: [YES] })).toMatchObject({ status: "sending" });
});

test("an approval whose answer was lost is looked up, not sent again", async () => {
  const jane = await waiting();
  const { api, service, id, reviewId } = jane;
  service.next("review", "lost_after");
  expect(await api.approve(id, { reviewId, edits: [YES] })).toMatchObject({ status: "sending" });
  expect(decisions(jane)).toHaveLength(1);
  expect(await outcomes(id)).toMatchObject([{ outcome: "made" }]);
});

test("an approval that never arrived can be given again", async () => {
  const jane = await waiting();
  const { api, service, id, reviewId } = jane;
  service.next("review", "lost_before");
  const first = api.approve(id, { reviewId, edits: [YES] });
  await expect(first).rejects.toMatchObject({ status: 503, code: "unknown_outcome" });
  expect(decisions(jane)).toEqual([]);
  expect((await api.review(id)).edits).toEqual([YES]);
  expect(await api.approve(id, { reviewId, edits: [YES] })).toMatchObject({ status: "sending" });
});

test("while nobody can say what became of an approval, no second one goes out for two minutes", async () => {
  const jane = await waiting();
  const { api, service, id, reviewId } = jane;
  service.next("review", "lost_before");
  const read = service.application;
  let reads = 0;
  service.application = (sentId) => (reads++ === 0 ? read(sentId) : Promise.reject(refusal(500, "internal_error")));
  const first = api.approve(id, { reviewId, edits: [YES] });
  await expect(first).rejects.toMatchObject({ status: 503, code: "unknown_outcome" });
  service.application = read;
  expect(await outcomes(id)).toMatchObject([{ outcome: "unknown" }]);
  const second = api.approve(id, { reviewId, edits: [YES] });
  await expect(second).rejects.toMatchObject({ status: 409, code: "already_deciding" });
  expect(decisions(jane)).toEqual([]);
  await db().query("UPDATE review_decisions SET created_at = now() - interval '3 minutes'");
  expect(await api.approve(id, { reviewId, edits: [YES] })).toMatchObject({ status: "sending" });
});

test("when the employer asks again, answers to the same questions are kept", async () => {
  const { api, service, id, sentId, reviewId } = await waiting();
  await api.review(id);
  const edits = [YES, { fieldId: "first_name", value: "Janet" }];
  await api.saveReviewDraft(id, { reviewId, edits });
  expect((await api.review(id)).edits).toEqual(edits);
  // The weekend question has another id, and the first name is asked in other words.
  const next = service.askReview(
    sentId,
    inventedForm().map((field) => {
      if (field.fieldId === "weekends") return { ...field, fieldId: "weekends_2" };
      return field.fieldId === "first_name" ? { ...field, label: "Legal first name" } : field;
    }),
  );
  await expect(api.saveReviewDraft(id, { reviewId, edits: [] })).resolves.toBeUndefined(); // we do not know yet
  await api.saveReviewDraft(id, { reviewId, edits });
  const review = await api.review(id);
  expect(review.reviewId).toBe(next.reviewId);
  expect(review.edits).toEqual([{ fieldId: "weekends_2", value: "1" }]);
  const late = api.saveReviewDraft(id, { reviewId, edits });
  await expect(late).rejects.toMatchObject({ status: 409, code: "form_changed" });
});

test("a lost approval after which the employer asks something else shows the new form", async () => {
  const jane = await waiting();
  const { api, service, id, sentId, reviewId } = jane;
  const review = service.review;
  service.next("review", "lost_after");
  service.review = async (...input) => {
    await review(...input).catch(() => {});
    service.askReview(sentId);
    throw refusal(502, "internal_error");
  };
  await expect(api.approve(id, { reviewId, edits: [YES] })).rejects.toMatchObject({ code: "form_changed" });
  service.review = review;
  expect((await api.review(id)).edits).toEqual([YES]);
  expect(await outcomes(id)).toMatchObject([{ outcome: "unknown", code: "another_form" }]);
});

test("rejecting ends it uncharged, and the job can be applied to again", async () => {
  const jane = await waiting();
  const { api, id, reviewId } = jane;
  const rejected = await api.reject(id, reviewId);
  expect(rejected).toMatchObject({
    status: "failed",
    charged: false,
    failure: { reason: "review_rejected", message: "You decided not to send this one.", canRetry: true },
  });
  expect((await api.account()).applicationsLeft.total).toBe(25);
  await expect(api.review(id)).rejects.toMatchObject({ status: 409, code: "not_waiting" });
  await db().query("UPDATE applications SET next_read_at = now() WHERE id = $1", [id]);
  await refreshDue();
  expect(await api.application(id)).toMatchObject({ status: "failed", failure: { reason: "review_rejected" } });
  await waiting(jane);
});

test("a form that expired is not there to approve", async () => {
  const { api, service, id, sentId, reviewId } = await waiting();
  service.fail(sentId, "review_expired", true);
  const late = api.approve(id, { reviewId, edits: [YES] });
  await expect(late).rejects.toMatchObject({ status: 409, code: "not_waiting" });
  expect(await api.application(id)).toMatchObject({ status: "failed", failure: { reason: "review_expired" } });
});

test("proposals of the person's own AI are shown beside the question and never sent by themselves", async () => {
  const jane = await waiting();
  const { api, id, reviewId } = jane;
  const drafts = spyOn(ai, "answerDraftsFor").mockResolvedValue(
    new Map([["weekends", { value: "1", basis: "Your resume says you worked weekend shifts." }]]),
  );
  const { fields, edits } = await api.review(id);
  expect(fields.at(-1)?.draft).toEqual({ value: "1", basis: "Your resume says you worked weekend shifts." });
  expect(edits).toEqual([]);
  await expect(api.approve(id, { reviewId, edits: [] })).rejects.toMatchObject({ code: "fix_answers" });
  expect(decisions(jane)).toEqual([]);
  drafts.mockRestore();
});

test("a form or a question the API does not have any more is closed when someone opens it", async () => {
  for (const decide of [
    ({ api, id }: Waiting) => api.review(id),
    ({ api, id, reviewId }: Waiting) => api.reject(id, reviewId),
  ]) {
    const jane = await waiting();
    await jane.api.review(jane.id);
    await jane.service.deleteMember();
    await expect(decide(jane)).rejects.toMatchObject({ status: 409, code: "not_waiting" });
    expect(await jane.api.application(jane.id)).toMatchObject({ status: "failed", charged: false });
  }
  const john = await waiting();
  john.service.askQuestions(john.sentId, [{ questionId: "notice", label: "Notice period" }]);
  await expect(john.api.review(john.id)).rejects.toMatchObject({ code: "not_waiting" });
  await john.service.deleteMember();
  const answers = [{ questionId: "notice", value: "Two weeks" }];
  await expect(john.api.answer(john.id, { answers })).rejects.toMatchObject({ status: 409, code: "not_waiting" });
  expect((await john.api.application(john.id)).status).toBe("failed");
});

test("an approval nobody can say anything about may have arrived, also once it was erased", async () => {
  const { api, service, id, reviewId } = await waiting();
  service.next("review", "lost_after");
  service.next("application", Promise.resolve(), "lost_before", "lost_before", "lost_before");
  await expect(api.approve(id, { reviewId, edits: [YES] })).rejects.toMatchObject({ code: "unknown_outcome" });
  expect((await api.application(id)).status).toBe("needs_review");
  await service.deleteMember();
  await db().query("UPDATE applications SET next_read_at = now() WHERE id = $1", [id]);
  await refreshDue();
  expect(await api.application(id)).toMatchObject({ status: "not_confirmed", charged: null });
});
