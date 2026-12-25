// Keeps our copy of each application in step with the API, which is asked because it does not tell us by itself.
import { giveBack, holdLeft } from "../balance";
import { db, transaction } from "../db";
import { log, logFailure } from "../log";
import { APIError, type ApplicationEvent, BRIEFLY, serviceFor } from "../tsenta/client";
import { linesOf, together } from "./form";
import { type KeptEvent, type Line, openJson, sealJson } from "./row";
import { send } from "./send";

const WAITING_FOR_THE_PERSON = 30 * 60;
const AT_ONCE = 8;
const WHILE_THEY_LOOK = 10_000;

interface Due {
  id: string;
  person_id: string;
  sent_id: string | null;
  reads: number;
  /** How many of this person's applications are on their way. */
  moving: number;
}

/**
 * Reads what is due, of one person or of everyone, and sends again what got no answer. Whatever calls this at the same
 * time gets other rows. Goes on until nothing is due or the time is up, and returns how many it read.
 */
export async function refreshDue({
  personId,
  until = Date.now() + WHILE_THEY_LOOK,
}: {
  personId?: string;
  until?: number;
} = {}): Promise<number> {
  let read = 0;
  // Each takes the next one when it is free, so an answer that is slow to come holds up one of them and not all.
  const reader = async (first: Due) => {
    for (let due: Due | undefined = first; due; ) {
      await refresh(due).catch((error) => logFailure("application_not_read", error));
      read += 1;
      [due] = Date.now() < until ? await claimDue(personId, 1) : [];
    }
  };
  await Promise.all((await claimDue(personId, AT_ONCE)).map(reader));
  return read;
}

/** In milliseconds. One that takes longer is sent once more later, under the same key. */
const SENDING_AGAIN = 15_000;

/** A claimed row is due again in a minute, so one whose read broke off is not lost. No call here takes that long. */
async function claimDue(personId: string | undefined, most: number): Promise<Due[]> {
  const { rows } = await db().query<Due>(
    `WITH due AS (
       SELECT id FROM applications WHERE next_read_at <= now() AND ($1::uuid IS NULL OR person_id = $1)
       ORDER BY next_read_at LIMIT $2 FOR UPDATE SKIP LOCKED
     )
     UPDATE applications SET next_read_at = now() + interval '1 minute' FROM due WHERE applications.id = due.id
     RETURNING applications.id, person_id, sent_id, reads,
       (SELECT count(*)::int FROM applications AS others WHERE others.person_id = applications.person_id
          AND others.next_read_at IS NOT NULL AND coalesce(others.status, '') NOT LIKE 'NEEDS_%') AS moving`,
    [personId ?? null, most],
  );
  return rows;
}

async function refresh(row: Due): Promise<void> {
  if (!row.sent_id) {
    const refusal = await send(row.person_id, row.id, SENDING_AGAIN);
    if (refusal) log("application_refused_later", { person: row.person_id, code: refusal.code });
    return;
  }
  const event = await readEvent(row.person_id, row.id, row.sent_id, BRIEFLY);
  if (event && !(await applyEvent(row.person_id, row.id, event))) await readAgain(row, event);
}

/** Null when the API does not know it any more, as after their data was erased there. */
export async function readEvent(
  personId: string,
  id: string,
  sentId: string,
  within?: number,
): Promise<ApplicationEvent | null> {
  try {
    return await serviceFor(personId, within).application(sentId);
  } catch (error) {
    // Any other 404 is about the way there and not about this application.
    const gone =
      error instanceof APIError && ["application_not_found", "application_deleted"].includes(error.code ?? "");
    if (!gone) throw error;
    await close(personId, id);
    return null;
  }
}

/** Nobody can say any more how it ended. One that waited for the person was not sent. Any other may have arrived. */
async function close(personId: string, id: string): Promise<void> {
  const notSent = await transaction(async (on) => {
    await holdLeft(personId, on);
    const { rowCount } = await on.query(
      `UPDATE applications SET state = 'refused', refusal_code = 'application_deleted', blocks_job = false,
         next_read_at = NULL, updated_at = now()
       WHERE id = $1 AND status IN ('NEEDS_REVIEW', 'NEEDS_ANSWERS') AND NOT EXISTS
         (SELECT 1 FROM review_decisions AS made WHERE application_id = $1 AND made.review_id = applications.review_id
            AND decision = 'approve' AND outcome <> 'refused')`,
      [id],
    );
    if (rowCount) await giveBack(id, on);
    return rowCount;
  });
  if (notSent) return;
  const event: KeptEvent = { status: "FAILED", failureReason: "outcome_unconfirmed", refunded: false };
  await db().query(
    `UPDATE applications SET status = 'FAILED', event = CASE WHEN status = 'FAILED' THEN event ELSE $2 END,
       next_read_at = NULL, updated_at = now()
     WHERE id = $1 AND state = 'accepted'`,
    [id, sealJson("event", personId, event)],
  );
}

/**
 * Nothing new. Each time the next read waits longer, and the more a person has on the way the slower each one is read:
 * all of them share the requests that may be made for one person.
 */
async function readAgain({ id, reads, moving }: Due, event: ApplicationEvent): Promise<void> {
  const wait = waitsForThem(event) ? untilTheyAnswer(event) : Math.max(5, moving) * Math.min(6, 1 + reads / 2);
  await db().query(
    "UPDATE applications SET reads = reads + 1, next_read_at = now() + make_interval(secs => $2) WHERE id = $1",
    [id, wait],
  );
}

const waitsForThem = ({ status }: ApplicationEvent) => status === "NEEDS_REVIEW" || status === "NEEDS_ANSWERS";

/** Half an hour, or less when the form expires before that. */
function untilTheyAnswer({ review }: ApplicationEvent): number {
  const left = review ? (Date.parse(review.expiresAt) - Date.now()) / 1000 + 5 : Number.POSITIVE_INFINITY;
  return Math.max(60, Math.min(WAITING_FOR_THE_PERSON, left));
}

/**
 * Records what the API said, once, and gives the application back with it when it says so. An older word never replaces a
 * newer one. Returns whether it was news.
 */
export async function applyEvent(personId: string, id: string, event: ApplicationEvent): Promise<boolean> {
  const { status, questions, review, submission, submittedForm, failure, failureReason, refunded } = event;
  const kept: KeptEvent = { status, questions, submission, failure, failureReason, refunded };
  const ended = status === "SUBMITTED" || status === "FAILED";
  const mayHaveArrived = (failure?.reason ?? failureReason) === "outcome_unconfirmed";
  const open = questions?.length ?? review?.fields.filter((field) => field.needsAnswer).length ?? 0;
  return transaction(async (on) => {
    if (refunded) await holdLeft(personId, on);
    const { rows } = await on.query<{ answers: Buffer | null }>(
      `UPDATE applications SET status = $3, event = $4, last_event_id = $5, last_event_at = $6, review_id = $7,
         review_expires_at = $8, question_count = $9, blocks_job = $10, submitted_at = $11, reads = 0,
         listing_id = coalesce(listing_id, $12), job_url = coalesce(job_url, $13), updated_at = now(),
         next_read_at = now() + make_interval(secs => $14)
       WHERE id = $1 AND person_id = $2 AND state = 'accepted'
         AND (last_event_at IS NULL OR last_event_at < $6 OR (last_event_at = $6 AND last_event_id <> $5))
       RETURNING answers`,
      [
        id,
        personId,
        status,
        sealJson("event", personId, kept),
        event.eventId,
        event.occurredAt,
        review?.reviewId ?? null,
        review?.expiresAt ?? null,
        open,
        status !== "FAILED" || mayHaveArrived,
        submission?.submittedAt ?? null,
        event.listingId ?? null,
        event.jobUrl ?? null,
        ended ? null : waitsForThem(event) ? untilTheyAnswer(event) : 5,
      ],
    );
    if (!rows[0]) return false;
    if (refunded) await giveBack(id, on);
    if (ended) await on.query("DELETE FROM review_drafts WHERE application_id = $1", [id]);
    if (submittedForm) {
      const approved = rows[0].answers ? openJson<Line[]>("answers", personId, rows[0].answers) : [];
      const answers = sealJson("answers", personId, together(approved, linesOf(submittedForm.fields)));
      await on.query("UPDATE applications SET answers = $2 WHERE id = $1", [id, answers]);
    }
    return true;
  });
}
