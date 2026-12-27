import { giveBack, holdLeft } from "../balance";
import { jobNow } from "../catalog";
import { db, transaction } from "../db";
import { dropUnusedResumes, resumeVersion } from "../resume-file";
import { cleanLine } from "../text";
import {
  type APIError,
  type ApplicationAccepted,
  type ApplicationBody,
  type CatalogJobDetail,
  serviceFor,
} from "../tsenta/client";
import { isOurTrouble, outcomeOf } from "../tsenta/outcome";
import { openJson } from "./row";
import { OUR_TROUBLE, type Refusal, refusalOf } from "./words";

/** The longest wait before what got no answer is sent again. */
const LONGEST_WAIT = 600;

/**
 * Sends one application, or sends it again: the body and its key were stored before the first time, so it is taken
 * once however often it arrives. Returns why it was refused, or null when it was accepted or got no answer yet.
 */
export async function send(personId: string, id: string, within?: number): Promise<Refusal | null> {
  const { rows } = await db().query<{
    request: Buffer;
    idempotency_key: string;
    resume_version_id: string;
    reads: number;
  }>(
    `SELECT request, idempotency_key, resume_version_id, reads FROM applications
     WHERE id = $1 AND person_id = $2 AND state = 'accepting'`,
    [id, personId],
  );
  const row = rows[0];
  if (!row) return null; // settled by someone else in the meantime
  const { candidate, ...rest } = openJson<ApplicationBody>("request", personId, row.request);
  const resume = await resumeVersion(personId, row.resume_version_id);
  if (!resume) throw new Error("The resume of an application that was not sent yet is gone.");
  const resumeBase64 = Buffer.from(resume).toString("base64");
  const service = serviceFor(personId, within);
  try {
    const body = { ...rest, candidate: { ...candidate, resumeBase64 } };
    await accepted(personId, id, await service.apply(body, { idempotencyKey: row.idempotency_key, requestId: id }));
    return null;
  } catch (error) {
    // Trouble with our own account ends the first try. A later one waits: the first may have arrived after all.
    if (outcomeOf(error) === "refused" || (isOurTrouble(error) && row.reads === 0)) {
      return await refused(personId, id, error as APIError);
    }
    const wait = Math.min(LONGEST_WAIT, 5 * 2 ** row.reads);
    await db().query(
      `UPDATE applications SET next_read_at = now() + make_interval(secs => $2), reads = reads + 1
       WHERE id = $1 AND state = 'accepting'`,
      [id, wait],
    );
    return null;
  }
}

async function accepted(personId: string, id: string, answer: ApplicationAccepted): Promise<void> {
  const { rows } = await db().query<{ listing_id: string | null; title: string | null }>(
    `UPDATE applications SET state = 'accepted', sent_id = $2, status = $3, listing_id = coalesce(listing_id, $4),
       resume_version_id = NULL, reads = 0, next_read_at = now() + interval '5 seconds', updated_at = now()
     WHERE id = $1 AND state = 'accepting' RETURNING listing_id, title`,
    [id, answer.applicationId, answer.status, answer.listingId ?? null],
  );
  await dropUnusedResumes(personId);
  if (!rows[0]?.listing_id || rows[0].title) return;
  // Someone applied with an address. The job is known after all, so the list can show more than the address.
  const job = await jobNow({ id: personId }, rows[0].listing_id).catch(() => null);
  if (job) await db().query("UPDATE applications SET title = $2, company = $3 WHERE id = $1", [id, ...nameOf(job)]);
}

export const nameOf = (job: CatalogJobDetail) => [cleanLine(job.title), cleanLine(job.companyName)] as const;

/** A refusal frees the job for another try and gives the application back. The row stays and says what happened. */
async function refused(personId: string, id: string, error: APIError): Promise<Refusal | null> {
  const code = isOurTrouble(error) ? OUR_TROUBLE : error.code;
  const settled = await transaction(async (on) => {
    await holdLeft(personId, on);
    const { rowCount } = await on.query(
      `UPDATE applications SET state = 'refused', refusal_code = $2, blocks_job = false,
         resume_version_id = NULL, next_read_at = NULL, updated_at = now()
       WHERE id = $1 AND state = 'accepting'`,
      [id, code],
    );
    if (rowCount) await giveBack(id, on);
    return rowCount;
  });
  await dropUnusedResumes(personId);
  return settled ? refusalOf(code) : null;
}
