// What a person changed on the employer's form, before any of it is sent. The API has the last word on what the form
// takes, so nothing here is stricter than its documentation.
import type { Edit } from "../../contract/schema";
import { type ReviewField, unansweredFields } from "../tsenta/client";

export interface Problem {
  fieldId: string;
  message: string;
}

export const NOT_ANSWERED = "This still needs an answer.";
export const NOT_TAKEN = "The company's form does not take this answer.";

/** Only what is different from the form as it stands, each field once, in the types the form uses. */
export function changesOf(fields: ReviewField[], edits: Edit[]): Edit[] {
  const last = new Map(edits.map((edit) => [edit.fieldId, edit]));
  return [...last.values()]
    .map((edit) => ({ ...edit, value: typed(fieldFor(fields, edit), edit.value) }))
    .filter((edit) => {
      const field = fieldFor(fields, edit);
      // The value of an upload is null as it stands, and null is also how it is left out.
      return leavesOut(field, edit) || !field || !same(field.value, edit.value);
    });
}

const fieldFor = (fields: ReviewField[], edit: Edit) => fields.find(({ fieldId }) => fieldId === edit.fieldId);
const same = (one: unknown, other: unknown) => JSON.stringify(one) === JSON.stringify(other);
const leavesOut = (field: ReviewField | undefined, edit: Edit) => field?.removable === true && edit.value === null;
const takesSeveral = ({ kind }: ReviewField) => kind === "multi_select" || kind === "checkbox";

/** A terminal and an agent have only text to give. */
function typed(field: ReviewField | undefined, value: Edit["value"]): Edit["value"] {
  if (!field || value === null) return value;
  if (field.options) return takesSeveral(field) && !Array.isArray(value) ? [String(value)] : value;
  if (field.kind === "boolean" || field.kind === "checkbox") {
    return value === "true" ? true : value === "false" ? false : value;
  }
  return value;
}

export function problemsIn(review: { reviewId: string; fields: ReviewField[]; expiresAt: string }, edits: Edit[]) {
  const problems = new Map<string, string>();
  for (const edit of edits) {
    const wrong = problemWith(fieldFor(review.fields, edit), edit);
    if (wrong) problems.set(edit.fieldId, wrong);
  }
  for (const { fieldId } of unansweredFields(review, edits)) problems.set(fieldId, NOT_ANSWERED);
  return [...problems].map(([fieldId, message]): Problem => ({ fieldId, message }));
}

function problemWith(field: ReviewField | undefined, edit: Edit): string | null {
  if (!field) return "This question is not on the form any more.";
  if (leavesOut(field, edit)) return null;
  if (!field.editable) return "This cannot be changed here.";
  if (edit.value === null || !field.options) return null;
  const chosen = [edit.value].flat().map(String);
  if (chosen.length > 1 && !takesSeveral(field)) return "Choose only one.";
  const offered = new Set(field.options.map(({ value }) => value));
  return chosen.every((value) => value === "" || offered.has(value)) ? null : "Choose one of the answers listed.";
}

/** The person's answers on a form that is another one now: those to a question that is still the same, word for word. */
export function carriedOver(before: ReviewField[], edits: Edit[], now: ReviewField[]): Edit[] {
  const kept = edits.flatMap((edit) => {
    const old = fieldFor(before, edit);
    if (!old) return [];
    const alike = now.filter((field) => (field.editable || field.removable) && sameQuestion(field, old));
    const field = alike.find(({ fieldId }) => fieldId === edit.fieldId) ?? (alike.length === 1 ? alike[0] : undefined);
    return field ? [{ fieldId: field.fieldId, value: edit.value }] : [];
  });
  return changesOf(now, kept);
}

const sameQuestion = (one: ReviewField, other: ReviewField) =>
  same([one.label, one.section, one.kind, one.options], [other.label, other.section, other.kind, other.options]);
