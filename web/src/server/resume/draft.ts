// The resume a person writes here, before it goes anywhere.
import { ApiError } from "../../contract/errors";
import type {
  Details,
  ResumeDocument,
  ResumeDraft,
  ResumeDraftInput,
  ResumeLook,
  ResumeUploaded,
} from "../../contract/schema";
import { cleanDocument, emptyDocument, fileNameFor, refuseTooLong, texts } from "../../resume/document";
import { isGerman } from "../../resume/words";
import { db } from "../db";
import type { Person } from "../keys";
import { countAgainst } from "../limits";
import { readPdfResume } from "../pdf-text";
import { readProfile } from "../profile";
import { getResume, putResume, type ResumeFile } from "../resume-file";
import { drawToSend } from "./draw";
import { openJson, sealJson } from "./sealed";

const DRAFT = "resume-draft";
const BUILT = "built-resume";

type Content = Pick<ResumeDraft, "document" | "unsure">;

/** The saved one, or one read from their PDF, or an empty one with their name and address. */
export async function readDraft(person: Person): Promise<ResumeDraft> {
  const saved = await savedDraft(person);
  if (saved) return saved;
  const file = await uploaded(person);
  return (file && (await fromFile(person, file))) ?? (await begun(person, emptyDocument(), []));
}

export async function readUpload(person: Person): Promise<ResumeDraft> {
  const read = await fromFile(person, await getResume(person));
  if (read) return read;
  throw new ApiError(
    422,
    "resume_not_read",
    "We cannot tell the parts of this PDF apart. It still goes with your applications as it is. To edit it here, type it in.",
  );
}

export async function saveDraft(person: Person, input: ResumeDraftInput): Promise<ResumeDraft> {
  const document = cleanDocument(input.document);
  refuseTooLong(document);
  const said = new Set(texts(document).map(([path]) => path));
  const content: Content = { document, unsure: (input.unsure ?? []).filter((path) => said.has(path)) };
  // The time comes back from the caller in milliseconds, and Postgres keeps a thousandth of those.
  const { rows } = await db().query<{ updated_at: Date }>(
    `INSERT INTO resume_drafts (person_id, document, look)
     SELECT $1, $2, $3
     WHERE $4 OR $5::timestamptz IS NULL OR EXISTS (SELECT 1 FROM resume_drafts WHERE person_id = $1)
     ON CONFLICT (person_id) DO UPDATE SET document = excluded.document, look = excluded.look, updated_at = now()
     WHERE $4 OR resume_drafts.updated_at < $5::timestamptz + interval '2 milliseconds'
     RETURNING updated_at`,
    [
      person.id,
      sealJson(DRAFT, person.id, content),
      JSON.stringify(input.look),
      input.replaces === undefined,
      input.replaces ?? null,
    ],
  );
  const [saved] = rows;
  if (!saved) throw draftChanged();
  return { ...content, look: input.look, updatedAt: saved.updated_at.toISOString() };
}

/** Two tabs, or a tab and another app: the older text must not take the place of the newer one unseen. */
export const draftChanged = () =>
  new ApiError(409, "draft_changed", "Your resume was changed in another tab or app since you opened it here.");

/** The saved draft becomes the PDF that goes with applications, as if they had uploaded it. */
export async function useDraft(person: Person): Promise<ResumeUploaded> {
  const draft = await savedDraft(person);
  if (!draft) throw new ApiError(409, "no_draft", "There is no resume to use yet. Save it first.");
  const { document, look } = draft;
  const bytes = await drawToSend(person, document, look);
  const uploaded = await putResume(person, { bytes, fileName: fileNameFor(document) });
  await db().query(
    `INSERT INTO built_resumes (person_id, sha256, document) VALUES ($1, sha256($2), $3)
     ON CONFLICT (person_id) DO UPDATE SET sha256 = excluded.sha256, document = excluded.document`,
    [person.id, bytes, sealJson(BUILT, person.id, document)],
  );
  return uploaded;
}

/** What the resume in use says, when it was built here. Null for an upload, whose fields nobody has checked. */
export async function documentInUse(person: Person): Promise<ResumeDocument | null> {
  const { rows } = await db().query<{ document: Buffer }>(
    `SELECT document FROM built_resumes
     JOIN profiles USING (person_id)
     JOIN resume_versions ON resume_versions.id = profiles.resume_version_id AND resume_versions.sha256 = built_resumes.sha256
     WHERE built_resumes.person_id = $1`,
    [person.id],
  );
  return rows[0] ? openJson(BUILT, person.id, rows[0].document) : null;
}

async function savedDraft(person: Person): Promise<ResumeDraft | null> {
  const { rows } = await db().query<{ document: Buffer; look: ResumeLook; updated_at: Date }>(
    "SELECT document, look, updated_at FROM resume_drafts WHERE person_id = $1",
    [person.id],
  );
  const [row] = rows;
  if (!row) return null;
  const content = openJson<Content>(DRAFT, person.id, row.document);
  return { ...content, look: row.look, updatedAt: row.updated_at.toISOString() };
}

async function uploaded(person: Person): Promise<ResumeFile | null> {
  try {
    return await getResume(person);
  } catch (error) {
    if (error instanceof ApiError && error.code === "no_resume") return null;
    throw error;
  }
}

async function fromFile(person: Person, { bytes }: ResumeFile): Promise<ResumeDraft | null> {
  await countAgainst("resume", person.id);
  const read = await readPdfResume(bytes);
  return read && begun(person, read.document, read.unsure);
}

/** A draft nobody has saved: what is missing at its top is taken from what they told us about themselves. */
async function begun(person: Person, document: ResumeDocument, unsure: string[]): Promise<ResumeDraft> {
  const { details } = await readProfile(person);
  const basics = { ...document.basics };
  basics.name ||= `${details.firstName} ${details.lastName}`.trim();
  basics.email ||= details.email || null;
  basics.phone ||= details.phone || null;
  if (!basics.location.city && !basics.location.countryCode && details.city)
    basics.location = { city: details.city, region: details.state, countryCode: details.country };
  if (basics.profiles.length === 0) basics.profiles = profilesOf(details);
  basics.url ||= details.website;
  const whole = { ...document, basics };
  return { document: whole, look: lookFor(whole, details), unsure, updatedAt: null };
}

const profilesOf = ({ linkedin, github }: Details) => [
  ...(linkedin ? [{ network: "LinkedIn", url: linkedin }] : []),
  ...(github ? [{ network: "GitHub", url: github }] : []),
];

const LETTER = new Set(["US", "CA", "MX", "PH", "CO", "CL"]);

/** The template that fits anyone, on the paper of their country and in the language they wrote in. */
function lookFor(document: ResumeDocument, details: Details): ResumeLook {
  const country = document.basics.location.countryCode ?? details.country;
  const words = texts(document).map(([, text]) => text);
  return {
    template: "classic",
    paper: LETTER.has(country) ? "letter" : "a4",
    language: isGerman(words.join(" ")) ? "de" : "en",
  };
}
