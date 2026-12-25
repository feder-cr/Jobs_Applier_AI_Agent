// The resume builder: a resume written here, and versions of it for single jobs.
import type { ResumeApi } from "../../contract/api";
import type { Queryable } from "../db";
import type { Person } from "../keys";
import { documentInUse, readDraft, readUpload, saveDraft, useDraft } from "./draft";
import { draw } from "./draw";
import { fieldsOf, type Structured } from "./fields";
import { approveTailored, deleteTailored, listTailored, propose, renderTailored } from "./tailored";

export type { Structured } from "./fields";
export { approvedResumeFor, tailoredStateFor } from "./tailored";

export function resumeApi(person: Person): ResumeApi {
  return {
    draft: () => readDraft(person),
    readUpload: () => readUpload(person),
    saveDraft: (input) => saveDraft(person, input),
    render: ({ document, look }) => draw(person, document, look),
    useDraft: () => useDraft(person),
    tailored: () => listTailored(person),
    propose: (listingId, document) => propose(person, listingId, document),
    approveTailored: (listingId, document) => approveTailored(person, listingId, document),
    deleteTailored: (listingId) => deleteTailored(person, listingId),
    renderTailored: (listingId) => renderTailored(person, listingId),
  };
}

/** What the resume in use says in fields, for the forms. Only for one built here: the person has checked those. */
export async function structuredFor(person: Person): Promise<Structured | null> {
  const document = await documentInUse(person);
  return document && fieldsOf(document);
}

/** Deletes the draft and every tailored version, in the transaction that deletes the resume or all of the data. */
export async function eraseResumes(personId: string, on: Queryable): Promise<void> {
  for (const table of ["resume_drafts", "built_resumes", "tailored_resumes"])
    await on.query(`DELETE FROM ${table} WHERE person_id = $1`, [personId]);
}
