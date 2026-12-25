// The PDF that goes with applications, uploaded or built here. Everything that sets or reads it comes through this file.
import { createHash } from "node:crypto";
import { ApiError } from "../contract/errors";
import { type Details, MAX_RESUME_BYTES, type ResumeUploaded } from "../contract/schema";
import { open, seal } from "./crypto";
import { db, holdPerson, type Queryable, transaction } from "./db";
import { patched } from "./details";
import type { Person } from "./keys";
import { countAgainst } from "./limits";
import { readPdf } from "./pdf-text";
import { changeProfile } from "./profile";
import { eraseResumes } from "./resume";
import { factsOf } from "./resume-facts";
import { cleanLine } from "./text";

export interface ResumeFile {
  bytes: Uint8Array;
  fileName: string;
}

const RESUME = "resume";

export async function putResume(person: Person, file: ResumeFile): Promise<ResumeUploaded> {
  if (file.bytes.length > MAX_RESUME_BYTES) throw resumeTooLarge();
  await countAgainst("upload", person.id);
  const read = startsAsPdf(file.bytes) ? await readPdf(file.bytes) : null;
  if (!read) {
    throw new ApiError(
      422,
      "resume_not_pdf",
      "This is not a PDF that can be opened. Save your resume as a PDF without a password and try again.",
    );
  }
  if (read.text.replace(/\s/g, "").length < 100) {
    throw new ApiError(
      422,
      "resume_no_text",
      "This PDF is a picture, with no text a company can read. Save your resume from the program it was written in.",
    );
  }
  const suggestions = factsOf(read);
  const kept = await transaction(async (on) => {
    await holdPerson(person.id, on);
    const version = await keepResume(person.id, file, on);
    await on.query(
      `INSERT INTO profiles (person_id, resume_version_id) VALUES ($1, $2)
       ON CONFLICT (person_id) DO UPDATE SET resume_version_id = excluded.resume_version_id, updated_at = now()`,
      [person.id, version.id],
    );
    await dropUnusedResumes(person.id, on);
    return version;
  });
  await fillIn(person, suggestions);
  const { fileName, uploadedAt } = kept;
  return { resume: { fileName, bytes: file.bytes.length, uploadedAt: uploadedAt.toISOString() }, suggestions };
}

export const resumeTooLarge = () =>
  new ApiError(413, "resume_too_large", "Your resume is over 4 MB. Save a smaller copy and try again.");

/** A PDF may have a few bytes in front of its first line. */
const startsAsPdf = (bytes: Uint8Array) => Buffer.from(bytes.subarray(0, 1024)).includes("%PDF-");

/** The same bytes stay the same version. */
export async function keepResume(
  personId: string,
  { bytes, fileName }: ResumeFile,
  on: Queryable,
): Promise<{ id: string; fileName: string; uploadedAt: Date }> {
  const { rows } = await on.query<{ id: string; fileName: string; uploadedAt: Date }>(
    `INSERT INTO resume_versions (person_id, file_name, bytes, sha256, pdf) VALUES ($1, $2, $3, $4, $5)
     ON CONFLICT (person_id, sha256) DO UPDATE SET file_name = excluded.file_name, created_at = now()
     RETURNING id, file_name AS "fileName", created_at AS "uploadedAt"`,
    [
      personId,
      pdfName(fileName),
      bytes.length,
      createHash("sha256").update(bytes).digest(),
      seal(RESUME, personId, bytes),
    ],
  );
  return rows[0] as { id: string; fileName: string; uploadedAt: Date };
}

function pdfName(fileName: string): string {
  const name = cleanLine(fileName.split(/[/\\]/).at(-1) ?? "")
    .replace(/\.pdf$/i, "")
    .replace(/["<>:|?*]/g, "");
  return `${name.slice(0, 100).trim() || "resume"}.pdf`;
}

/** Only what is still empty: what the person typed themselves is never replaced. */
async function fillIn(person: Person, { titles, ...facts }: ResumeUploaded["suggestions"]): Promise<void> {
  await changeProfile(person, (now) => {
    // A first name of one person and a last name of another would be worse than none.
    const named = Boolean(now.details.firstName || now.details.lastName);
    const details = Object.fromEntries(
      Object.entries(facts).filter(([field, fact]) => {
        if (now.details[field as keyof Details] || (named && field.endsWith("Name"))) return false;
        return fits(() => patched(now, { details: { [field]: fact } }));
      }),
    );
    return { details, ...(titles && now.search.titles.length === 0 && { search: { titles } }) };
  });
}

function fits(check: () => unknown): boolean {
  try {
    check();
    return true;
  } catch {
    return false;
  }
}

/** Refuses with 404 `no_resume` when there is none. */
export async function getResume(person: Person): Promise<ResumeFile> {
  const { rows } = await db().query<{ pdf: Buffer; file_name: string }>(
    `SELECT pdf, file_name FROM resume_versions
     WHERE id = (SELECT resume_version_id FROM profiles WHERE person_id = $1) AND person_id = $1`,
    [person.id],
  );
  if (!rows[0]) throw new ApiError(404, "no_resume", "There is no resume yet. Add yours as a PDF.");
  return { bytes: open(RESUME, person.id, rows[0].pdf), fileName: rows[0].file_name };
}

/** The bytes of one version, for an application that is waiting to be sent with it. */
export async function resumeVersion(personId: string, versionId: string): Promise<Uint8Array | null> {
  const { rows } = await db().query<{ pdf: Buffer }>(
    "SELECT pdf FROM resume_versions WHERE id = $1 AND person_id = $2",
    [versionId, personId],
  );
  return rows[0] ? open(RESUME, personId, rows[0].pdf) : null;
}

/** Erases the resume and everything made from it. An application on its way keeps its copy until it is sent. */
export async function deleteResume(person: Person): Promise<void> {
  await transaction(async (on) => {
    await holdPerson(person.id, on);
    await on.query("UPDATE profiles SET resume_version_id = NULL, updated_at = now() WHERE person_id = $1", [
      person.id,
    ]);
    await eraseResumes(person.id, on);
    await dropUnusedResumes(person.id, on);
  });
}

export async function dropUnusedResumes(personId: string, on: Queryable = db()): Promise<void> {
  await on.query(
    `DELETE FROM resume_versions WHERE person_id = $1
       AND NOT EXISTS (SELECT 1 FROM profiles WHERE profiles.resume_version_id = resume_versions.id)
       AND NOT EXISTS (SELECT 1 FROM applications WHERE applications.resume_version_id = resume_versions.id)`,
    [personId],
  );
}
