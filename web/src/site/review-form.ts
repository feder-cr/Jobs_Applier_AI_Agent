// The rules of the review screen, apart from how it looks. Shared by the page and the example on the front page.
import type { Edit, ReviewField } from "@/contract/schema";

export type Value = Edit["value"];
/** Answers the person gave or changed, by field. */
export type Edits = ReadonlyMap<string, Value>;

/** What the person gets to answer with. A kind this version does not know is answered in words, like text. */
export type Control =
  | "line"
  | "email"
  | "phone"
  | "link"
  | "date"
  | "text"
  | "yes_no"
  | "tick"
  | "one"
  | "list"
  | "many"
  | "file"
  | "reading";

type Asked = Pick<ReviewField, "kind" | "options"> & { fileName?: string | null };

export function controlFor({ kind, options, fileName }: Asked): Control {
  const choices = options?.length ?? 0;
  switch (kind) {
    case "display":
      return "reading";
    case "file":
      return "file";
    case "cover_letter":
      return fileName ? "file" : "text";
    case "textarea":
      return "text";
    case "email":
    case "phone":
    case "date":
      return kind;
    case "url":
      return "link";
    case "boolean":
      return "yes_no";
    case "checkbox":
      return choices > 0 ? "many" : "tick";
    case "multi_select":
      return choices > 0 ? "many" : "line";
    case "radio":
    case "single_select":
    case "typeahead":
      if (choices === 0) return "line";
      return choices <= 6 ? "one" : "list";
    default:
      return "line";
  }
}

/** 0 and "no" are answers. Nothing, blanks and empty lists are not. */
export function isAnswer(value: Value): boolean {
  if (value === null) return false;
  if (typeof value === "string") return value.trim() !== "";
  return Array.isArray(value) ? value.some((one) => one.trim() !== "") : true;
}

export const valueIn = (field: ReviewField, edits: Edits): Value =>
  edits.get(field.fieldId) ?? (edits.has(field.fieldId) ? null : field.value);

/** Whether the form cannot go yet because of this field: an open question, or a required answer that was emptied. */
export function isOpen(field: ReviewField, edits: Edits): boolean {
  if (edits.has(field.fieldId)) return (field.required || field.needsAnswer) && !isAnswer(valueIn(field, edits));
  return field.needsAnswer;
}

const same = (a: Value, b: Value) => JSON.stringify(a) === JSON.stringify(b);

/** An upload has no value of its own, so nothing is what it is changed to when it is left out. */
const leavesOut = (field: ReviewField, value: Value) => field.removable && value === null;

/** Writes one answer down. Going back to what was there is no change, except on a question that was left open. */
export function withEdit(edits: Edits, field: ReviewField, value: Value): Edits {
  const next = new Map(edits);
  if (!field.needsAnswer && !leavesOut(field, value) && same(value, field.value)) next.delete(field.fieldId);
  else next.set(field.fieldId, value);
  return next;
}

export function withoutEdit(edits: Edits, fieldId: string): Edits {
  const next = new Map(edits);
  next.delete(fieldId);
  return next;
}

/** What is sent to the server: only fields that are in this form and may be changed or left out. */
export function editList(fields: ReviewField[], edits: Edits): Edit[] {
  return fields.flatMap((field) => {
    const value = edits.get(field.fieldId);
    if (value === undefined || !(field.editable || leavesOut(field, value))) return [];
    return [{ fieldId: field.fieldId, value }];
  });
}

export const editsFrom = (list: Edit[]): Edits => new Map(list.map(({ fieldId, value }) => [fieldId, value]));

/** Whether an upload is the resume, which is the one file AIHawk can open. A form names its files in its own words. */
export const isResume = ({ kind, label }: ReviewField) => kind === "file" && /\b(resume|cv)\b|résumé/i.test(label);

/** An answer in the words of the form. */
export function inWords(field: ReviewField, value: Value): string {
  if (!isAnswer(value)) return "";
  if (same(value, field.value) && field.shown) return field.shown;
  if (typeof value === "boolean") return value ? "Yes" : "No";
  const label = (one: string) => field.options?.find((option) => option.value === one)?.label ?? one;
  return Array.isArray(value) ? value.map(label).join(", ") : label(String(value));
}

/** The form in the order the company has it, cut where the section changes. */
export function sectionsOf(fields: ReviewField[]): { name: string | null; fields: ReviewField[] }[] {
  const sections: { name: string | null; fields: ReviewField[] }[] = [];
  for (const field of fields) {
    const last = sections.at(-1);
    if (last && last.name === field.section) last.fields.push(field);
    else sections.push({ name: field.section, fields: [field] });
  }
  return sections;
}

/** Only addresses that a link may lead to. The company wrote them. */
export const safeLinks = (links: ReviewField["links"]) =>
  links.filter(({ url }) => URL.canParse(url) && new URL(url).protocol === "https:");

/** What changed between two versions of a form, for the person who was reading the first. */
export function whatChanged(
  before: ReviewField[],
  after: ReviewField[],
): { added: ReviewField[]; gone: ReviewField[] } {
  const name = ({ label, section, kind, options }: ReviewField) => JSON.stringify([label, section, kind, options]);
  const had = new Set(before.map(name));
  const has = new Set(after.map(name));
  return {
    added: after.filter((field) => !had.has(name(field))),
    gone: before.filter((field) => !has.has(name(field))),
  };
}
