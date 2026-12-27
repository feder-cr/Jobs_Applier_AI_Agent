// Versions of a resume for one job. An AI proposes one, the person reads what is different and approves it, and from
// then on it goes with their application to that job instead of their usual resume.
import { ApiError } from "../../contract/errors";
import type { JobDetail, ResumeChange, ResumeDocument, ResumeLook, TailoredResume } from "../../contract/schema";
import { changesBetween } from "../../resume/changes";
import { cleanDocument, fileNameFor, refuseTooLong } from "../../resume/document";
import { checkTailored } from "../../resume/tailored";
import { jobNow } from "../catalog";
import { open, seal } from "../crypto";
import { db } from "../db";
import type { Person } from "../keys";
import type { ResumeFile } from "../resume-file";
import { cleanLine } from "../text";
import { APIError } from "../tsenta/client";
import { readDraft } from "./draft";
import { draw, drawToSend } from "./draw";
import { openJson, sealJson } from "./sealed";

const CONTENT = "tailored-resume";
const PDF = "tailored-pdf";
const MOST = 200;

interface Content {
  document: ResumeDocument;
  /** The resume it was made from, as it was then. */
  base: ResumeDocument;
  changes: ResumeChange[];
}
interface Row {
  listing_id: string;
  job_title: string | null;
  company: string | null;
  state: TailoredResume["state"];
  content: Buffer;
  look: ResumeLook;
  created_at: Date;
}
const ROW = "listing_id, job_title, company, state, content, look, created_at";

export async function listTailored(person: Person): Promise<TailoredResume[]> {
  const { rows } = await db().query<Row>(
    `SELECT ${ROW} FROM tailored_resumes WHERE person_id = $1 ORDER BY created_at DESC, listing_id`,
    [person.id],
  );
  return rows.map((row) => shown(row, contentOf(person, row)));
}

/** Checked against the resume, because an AI wrote it: it may choose the words and the order, and add nothing. */
export async function propose(person: Person, listingId: string, proposed: ResumeDocument): Promise<TailoredResume> {
  const { document: base, look } = await readDraft(person);
  if (base.work.length + base.education.length === 0)
    throw new ApiError(409, "no_resume", "There is no resume to start from yet. Add yours first.");
  const document = cleanDocument(proposed);
  refuseTooLong(document);
  const problems = checkTailored(base, document);
  if (problems.length > 0)
    throw new ApiError(422, "not_in_resume", "This version says things that your resume does not.", { problems });
  // Drawn now, so that a character no template can print is refused while its author can still change it.
  await draw(person, document, look);
  const { title, company } = await jobOf(person, listingId);
  const content: Content = { document, base, changes: changesBetween(base, document) };
  const { rows } = await db().query<Row>(
    `INSERT INTO tailored_resumes AS kept (person_id, listing_id, job_title, company, state, content, look)
     SELECT $1, $2, $3, $4, 'proposed', $5, $6
     WHERE (SELECT count(*) FROM tailored_resumes WHERE person_id = $1 AND listing_id <> $2) < ${MOST}
     ON CONFLICT (person_id, listing_id) DO UPDATE SET
       job_title = excluded.job_title, company = excluded.company, content = excluded.content, look = excluded.look,
       created_at = now()
     WHERE kept.state = 'proposed'
     RETURNING ${ROW}`,
    [person.id, listingId, title, company, sealJson(CONTENT, person.id, content), JSON.stringify(look)],
  );
  if (rows[0]) return shown(rows[0], content);
  if ((await tailoredStateFor(person, listingId)) === "approved")
    throw new ApiError(
      409,
      "already_approved",
      "You approved a resume for this job already. Delete that one first to make another.",
    );
  throw new ApiError(
    409,
    "too_many_resumes",
    `You have ${MOST} resumes for single jobs. Delete some that you no longer need.`,
  );
}

/** The person's own word: they may change anything, and what they approve is kept as the file that will be sent. */
export async function approveTailored(
  person: Person,
  listingId: string,
  edited: ResumeDocument,
): Promise<TailoredResume> {
  const row = await rowOf(person, listingId);
  const { base } = contentOf(person, row);
  const document = cleanDocument(edited);
  const pdf = await drawToSend(person, document, row.look);
  const content: Content = { document, base, changes: changesBetween(base, document) };
  const { rows } = await db().query<Row>(
    `UPDATE tailored_resumes SET state = 'approved', content = $3, pdf = $4
     WHERE person_id = $1 AND listing_id = $2 RETURNING ${ROW}`,
    [person.id, listingId, sealJson(CONTENT, person.id, content), seal(PDF, person.id, pdf)],
  );
  if (!rows[0]) throw notThere();
  return shown(rows[0], content);
}

export async function deleteTailored(person: Person, listingId: string): Promise<void> {
  await db().query("DELETE FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2", [person.id, listingId]);
}

/** Once approved, the very file that will be sent. */
export async function renderTailored(person: Person, listingId: string): Promise<Uint8Array> {
  const approved = await approvedResumeFor(person, listingId);
  if (approved) return approved.bytes;
  const row = await rowOf(person, listingId);
  return draw(person, contentOf(person, row).document, row.look);
}

/** The resume the person approved for this job, to send instead of their usual one. */
export async function approvedResumeFor(person: Person, listingId: string): Promise<ResumeFile | null> {
  const { rows } = await db().query<Pick<Row, "content"> & { pdf: Buffer }>(
    "SELECT content, pdf FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2 AND state = 'approved'",
    [person.id, listingId],
  );
  const [row] = rows;
  if (!row) return null;
  return { bytes: open(PDF, person.id, row.pdf), fileName: fileNameFor(contentOf(person, row).document) };
}

/** Whether there is a resume made for this job, and whether the person approved it. */
export async function tailoredStateFor(person: Person, listingId: string): Promise<JobDetail["tailoredResume"]> {
  const { rows } = await db().query<Pick<Row, "state">>(
    "SELECT state FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2",
    [person.id, listingId],
  );
  return rows[0]?.state ?? null;
}

async function rowOf(person: Person, listingId: string): Promise<Row> {
  const { rows } = await db().query<Row>(
    `SELECT ${ROW} FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2`,
    [person.id, listingId],
  );
  if (!rows[0]) throw notThere();
  return rows[0];
}

export const notThere = () => new ApiError(404, "tailored_resume_not_found", "There is no resume made for this job.");

const contentOf = (person: Person, { content }: Pick<Row, "content">) => openJson<Content>(CONTENT, person.id, content);

const shown = (row: Row, { document, changes }: Content): TailoredResume => ({
  listingId: row.listing_id,
  jobTitle: row.job_title,
  company: row.company,
  state: row.state,
  document,
  look: row.look,
  changes,
  createdAt: row.created_at.toISOString(),
});

/** Only for the list the person sees, so a resume for a job is kept without them when the API does not say. */
async function jobOf(person: Person, listingId: string): Promise<{ title: string | null; company: string | null }> {
  try {
    const { title, companyName } = await jobNow(person, listingId);
    return { title: cleanLine(title), company: cleanLine(companyName) };
  } catch (error) {
    if (error instanceof APIError && (error.status === 404 || error.status === 410)) {
      throw new ApiError(404, "job_not_found", "This job is not open any more.");
    }
    if (!(error instanceof APIError || error instanceof ApiError)) throw error;
    return { title: null, company: null };
  }
}
