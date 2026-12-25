// The form is filled in and waits. The person reads it, changes answers, and says yes or no: once, to exactly the form
// they saw.
import { ApiError } from "../../contract/errors";
import type { Application, Edit, Review, ReviewDraftInput } from "../../contract/schema";
import { answerDraftsFor } from "../ai";
import { giveBack, holdLeft } from "../balance";
import { db, transaction } from "../db";
import type { Person } from "../keys";
import { countryName } from "../places";
import {
  type APIError,
  type ApplicationBody,
  type ApplicationEvent,
  type Review as FormToReview,
  type ReviewDecision,
  type ReviewField,
  serviceFor,
} from "../tsenta/client";
import { isOurTrouble, outcomeOf } from "../tsenta/outcome";
import { carriedOver, changesOf, NOT_ANSWERED, NOT_TAKEN, type Problem, problemsIn } from "./edits";
import { fieldOf, linesOf } from "./form";
import { applicationNow, rowOf } from "./read";
import { applyEvent, readEvent } from "./refresh";
import { applicationOf, type KeptEvent, openJson, type Row, sealJson } from "./row";

const notWaiting = () => new ApiError(409, "not_waiting", "There is nothing to review here right now.");
const formChanged = () =>
  new ApiError(
    409,
    "form_changed",
    "The company's form changed. Read it again. Your answers to the same questions are kept.",
  );
const alreadyDeciding = () =>
  new ApiError(409, "already_deciding", "This application is being sent or rejected already. Look again in a minute.");
const fixAnswers = (problems: Problem[]) =>
  new ApiError(422, "fix_answers", "Some answers need another look before this can be sent.", { problems });
const unknownOutcome = () =>
  new ApiError(
    503,
    "unknown_outcome",
    "AIHawk could not tell whether that arrived. Open the application again before you decide.",
  );

export async function readReview(person: Person, applicationId: string): Promise<Review> {
  const { row, review } = await waitingForm(person, applicationId);
  const [edits, drafts, request] = await Promise.all([
    editsFor(person, row.id, review),
    answerDraftsFor(person, row.id),
    requestOf(row),
  ]);
  const { firstName, lastName, email, phone, city, state, postalCode, country } = request.body.candidate;
  const place = [city, state, postalCode, countryName(country ?? "")].filter(Boolean).join(", ");
  const { resumeFileName, tailored } = request;
  return {
    application: applicationOf(row),
    reviewId: review.reviewId,
    fields: review.fields.map((field) => fieldOf(field, drafts.get(field.fieldId) ?? null)),
    sentWithIt: { name: `${firstName} ${lastName}`, email, phone, place, resumeFileName, tailored },
    edits,
    expiresAt: review.expiresAt,
  };
}

export async function saveDraft(person: Person, applicationId: string, input: ReviewDraftInput): Promise<void> {
  const row = await rowOf(person, applicationId);
  if (row.shown !== "needs_review") throw notWaiting();
  const { rows } = await db().query<{ content: Buffer }>(
    "SELECT content FROM review_drafts WHERE application_id = $1 AND review_id = $2",
    [row.id, input.reviewId],
  );
  // The form was kept when it was shown. Another one is here now, or this one was never shown.
  if (!rows[0] || row.review_id !== input.reviewId) throw formChanged();
  const { fields } = openJson<Draft>("review", person.id, rows[0].content);
  await keep(person, row.id, input.reviewId, { fields, edits: changesOf(fields, input.edits) });
}

/** Sends the application, with the person's changes in it. */
export function approve(person: Person, applicationId: string, input: ReviewDraftInput): Promise<Application> {
  return decide(person, applicationId, "approve", input.reviewId, input.edits);
}

export function reject(person: Person, applicationId: string, reviewId: string): Promise<Application> {
  return decide(person, applicationId, "reject", reviewId, []);
}

/** When to look what became of a decision that got no answer, in milliseconds. Tests make it shorter. */
export const lookAgainAfter = [2000, 5000, 10_000];

async function decide(
  person: Person,
  applicationId: string,
  decision: ReviewDecision,
  reviewId: string,
  typedEdits: Edit[],
): Promise<Application> {
  const { row, review } = await waitingForm(person, applicationId, reviewId);
  const edits = changesOf(review.fields, typedEdits);
  const draft = { fields: review.fields, edits };
  if (decision === "approve") {
    // Kept first: whatever happens next, their answers are not lost.
    await keep(person, row.id, reviewId, draft);
    const problems = problemsIn(review, edits);
    if (problems.length > 0) throw fixAnswers(problems);
  }
  const claim = await claimDecision(person, row.id, reviewId, decision, draft);
  const service = serviceFor(person.id);
  try {
    await service.review(row.sent_id, { reviewId, decision, ...(edits.length > 0 && { edits }) });
  } catch (error) {
    if (outcomeOf(error) === "unknown") return lookAgain(person, row, reviewId, claim, decision, draft);
    await settle(claim, "refused", (error as APIError).code);
    if (isOurTrouble(error)) throw error;
    if (outcomeOf(error) === "later") {
      throw new ApiError(503, "unavailable", "AIHawk is busy, and nothing was sent. Try again in a minute.");
    }
    throw refusalOf(error as APIError);
  }
  await made(person, row.id, claim, decision, draft);
  return applicationNow(person, row.id);
}

/** The form that waits, read this moment. With `reviewId`, only if it is still the one the person read. */
async function waitingForm(person: Person, applicationId: string, reviewId?: string) {
  const known = await rowOf(person, applicationId);
  if (!known.sent_id || known.state !== "accepted") throw notWaiting();
  const event = await readEvent(person.id, known.id, known.sent_id);
  if (!event) throw notWaiting();
  await applyEvent(person.id, known.id, event);
  const { review } = event;
  if (event.status !== "NEEDS_REVIEW" || !review || (await decided(known.id, review.reviewId))) throw notWaiting();
  if (reviewId !== undefined && review.reviewId !== reviewId) throw formChanged();
  return { row: { ...(await rowOf(person, known.id)), sent_id: known.sent_id }, review };
}

/**
 * Whether this form had its yes or no a moment ago, which the API may not show yet. When the form still waits minutes
 * later, that decision never arrived, and the person can make it again. Only one is taken for each form, so a very
 * late first one cannot send the application twice.
 */
async function decided(id: string, reviewId: string): Promise<boolean> {
  await db().query(
    `UPDATE review_decisions SET outcome = 'refused', code = 'not_arrived', settled_at = now()
     WHERE application_id = $1 AND review_id = $2 AND outcome <> 'refused' AND created_at < now() - interval '2 minutes'`,
    [id, reviewId],
  );
  const { rowCount } = await db().query(
    "SELECT 1 FROM review_decisions WHERE application_id = $1 AND review_id = $2 AND outcome = 'made'",
    [id, reviewId],
  );
  return Boolean(rowCount);
}

/** What the person has done on a form and not sent, and the form they did it on. */
interface Draft {
  fields: ReviewField[];
  edits: Edit[];
}

async function keep(person: Person, id: string, reviewId: string, draft: Draft): Promise<void> {
  await db().query(
    `INSERT INTO review_drafts (application_id, review_id, content) VALUES ($1, $2, $3)
     ON CONFLICT (application_id) DO UPDATE
       SET review_id = excluded.review_id, content = excluded.content, updated_at = now()`,
    [id, reviewId, sealJson("review", person.id, draft)],
  );
}

/** Their edits for this form, taken over from the one before it where the question is the same. */
async function editsFor(person: Person, id: string, { reviewId, fields }: FormToReview): Promise<Edit[]> {
  const { rows } = await db().query<{ review_id: string; content: Buffer }>(
    "SELECT review_id, content FROM review_drafts WHERE application_id = $1",
    [id],
  );
  const before = rows[0] && openJson<Draft>("review", person.id, rows[0].content);
  if (before && rows[0]?.review_id === reviewId) return before.edits;
  const edits = before ? carriedOver(before.fields, before.edits, fields) : [];
  await keep(person, id, reviewId, { fields, edits });
  return edits;
}

async function requestOf(row: Row) {
  const { rows } = await db().query<{ request: Buffer; resume_file_name: string; tailored: boolean }>(
    "SELECT request, resume_file_name, tailored FROM applications WHERE id = $1",
    [row.id],
  );
  const { request, resume_file_name, tailored } = rows[0] as (typeof rows)[number];
  const body = openJson<ApplicationBody>("request", row.person_id, request);
  return { body, resumeFileName: resume_file_name, tailored };
}

/** Of two devices that decide at the same moment, one gets the claim. */
async function claimDecision(person: Person, id: string, reviewId: string, decision: ReviewDecision, draft: Draft) {
  const { rows } = await db().query<{ id: string }>(
    `INSERT INTO review_decisions (application_id, review_id, decision, content, key_id) VALUES ($1, $2, $3, $4, $5)
     ON CONFLICT DO NOTHING RETURNING id`,
    [id, reviewId, decision, sealJson("review", person.id, draft), person.keyId],
  );
  if (!rows[0]) throw alreadyDeciding();
  return rows[0].id;
}

async function settle(claim: string, outcome: "made" | "unknown" | "refused", code: string | null = null) {
  await db().query("UPDATE review_decisions SET outcome = $2, code = $3, settled_at = now() WHERE id = $1", [
    claim,
    outcome,
    code,
  ]);
}

async function made(person: Person, id: string, claim: string, decision: ReviewDecision, draft: Draft): Promise<void> {
  await settle(claim, "made");
  if (decision === "approve") {
    await db().query(
      `UPDATE applications SET answers = $2, updated_at = now(), reads = 0,
         status = CASE WHEN status = 'NEEDS_REVIEW' THEN 'SUBMITTING' ELSE status END,
         next_read_at = CASE WHEN status = 'NEEDS_REVIEW' THEN now() + interval '5 seconds' ELSE next_read_at END
       WHERE id = $1`,
      [id, sealJson("answers", person.id, linesOf(draft.fields, draft.edits))],
    );
    return;
  }
  const event: KeptEvent = { status: "FAILED", failureReason: "review_rejected", refunded: true };
  await transaction(async (on) => {
    await holdLeft(person.id, on);
    const { rowCount } = await on.query(
      `UPDATE applications SET status = 'FAILED', event = $2, blocks_job = false, updated_at = now(), reads = 0,
         next_read_at = now() + interval '5 seconds'
       WHERE id = $1 AND status = 'NEEDS_REVIEW'`,
      [id, sealJson("event", person.id, event)],
    );
    if (rowCount) await giveBack(id, on);
  });
}

/** The decision went out and no answer came back. It is never sent a second time from here: we look what became of it. */
async function lookAgain(
  person: Person,
  row: Row & { sent_id: string },
  reviewId: string,
  claim: string,
  decision: ReviewDecision,
  draft: Draft,
): Promise<Application> {
  let last: ApplicationEvent | null = null;
  for (const wait of lookAgainAfter) {
    await new Promise((resolve) => setTimeout(resolve, wait));
    last = await serviceFor(person.id)
      .application(row.sent_id)
      .catch((error) => {
        outcomeOf(error); // throws what is no answer of the API's
        return null;
      });
    if (!last || (last.status === "NEEDS_REVIEW" && last.review?.reviewId === reviewId)) continue;
    if (last.status === "NEEDS_REVIEW") {
      await applyEvent(person.id, row.id, last);
      await settle(claim, "unknown", "another_form");
      throw formChanged();
    }
    await made(person, row.id, claim, decision, draft);
    await applyEvent(person.id, row.id, last);
    return applicationNow(person, row.id);
  }
  // Still the same form: the decision did not arrive, and they can make it again.
  if (last) await settle(claim, "refused", "not_arrived");
  else await settle(claim, "unknown");
  throw unknownOutcome();
}

function refusalOf(error: APIError): ApiError {
  const { status, code, missingFields } = error;
  if (status === 422 && missingFields?.length) {
    const message = code === "missing_fields" ? NOT_ANSWERED : NOT_TAKEN;
    return fixAnswers(missingFields.map((fieldId) => ({ fieldId, message })));
  }
  if (code === "review_outdated") return formChanged();
  if (code === "review_in_progress") return alreadyDeciding();
  if (status === 409 || status === 404 || status === 410) return notWaiting();
  return new ApiError(422, "fix_answers", "The company's form does not take these answers. Check them and try again.", {
    problems: [],
  });
}
