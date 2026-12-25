import { createHash } from "node:crypto";
import { ApiError } from "../../contract/errors";
import type { ResumeDocument, ResumeLook } from "../../contract/schema";
import { lengthOf } from "../../resume/document";
import type { Person } from "../keys";
import { countAgainst } from "../limits";

const MOST_KEPT = 30;
const KEPT_FOR = 5 * 60_000;
const kept = new Map<string, Promise<Uint8Array>>();

/** The resume as a PDF. Someone who tries the templates one after the other gets each from memory the second time. */
export function draw(person: Person, document: ResumeDocument, look: ResumeLook): Promise<Uint8Array> {
  const today = new Date().toISOString().slice(0, 10); // it is written into the file
  const key = createHash("sha256")
    .update(JSON.stringify([person.id, today, look, document]))
    .digest("hex");
  const before = kept.get(key);
  if (before) return before;
  const pdf = drawNow(person, document, look);
  kept.set(key, pdf);
  const forget = () => kept.delete(key);
  pdf.catch(forget);
  setTimeout(forget, KEPT_FOR).unref();
  const [oldest] = kept.keys();
  if (kept.size > MOST_KEPT && oldest) kept.delete(oldest);
  return pdf;
}

async function drawNow(person: Person, document: ResumeDocument, look: ResumeLook): Promise<Uint8Array> {
  await countAgainst("resume", person.id);
  // Loaded when first needed: the renderer and its fonts are most of what this server weighs.
  const { renderResume } = await import("../../resume/render");
  return renderResume(document, look);
}

/** The resume as a PDF that goes to an employer. */
export async function drawToSend(person: Person, document: ResumeDocument, look: ResumeLook): Promise<Uint8Array> {
  if (!document.basics.name.trim() || lengthOf(document) < 200)
    throw new ApiError(
      422,
      "resume_unfinished",
      "This resume is not ready to send. Add your name and your work or your education first.",
    );
  return draw(person, document, look);
}
