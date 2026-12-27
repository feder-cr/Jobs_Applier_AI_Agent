// The employer's form in the shapes a person reads. Every word of it is the employer's, so it is cleaned first.
import type { Edit, Question, ReviewField } from "../../contract/schema";
import { clean, cleanLine, httpsLink } from "../text";
import type { ReviewField as FormField, Question as FormQuestion, SubmittedField } from "../tsenta/client";
import type { Line } from "./row";

export function fieldOf(field: FormField, draft: ReviewField["draft"]): ReviewField {
  return {
    fieldId: field.fieldId,
    section: cleanLine(field.section ?? "") || null,
    label: clean(field.label),
    kind: field.kind,
    value: field.value,
    shown: inWords(field.displayValue),
    options: field.options?.map(({ label, value }) => ({ label: cleanLine(label) || value, value })) ?? null,
    required: field.required,
    editable: field.editable,
    needsAnswer: field.needsAnswer,
    fileName: field.fileName ? cleanLine(field.fileName) : null,
    removable: field.removable ?? false,
    links: (field.links ?? []).flatMap(({ label, url }) => {
      const link = httpsLink(url);
      return link ? [{ label: cleanLine(label) || link, url: link }] : [];
    }),
    draft,
  };
}

const inWords = (words: string | string[] | undefined) =>
  words === undefined ? null : clean([words].flat().join(", "));

/** The kinds of a form's field in the few ways a question can be asked. */
export function questionOf({ questionId, label, kind, options, choices, section }: FormQuestion): Question {
  const given = choices ?? options?.map((option) => ({ label: option, value: option })) ?? null;
  const all = given?.map((choice) => ({ label: cleanLine(choice.label) || choice.value, value: choice.value })) ?? null;
  const question = { questionId, label: clean(label), context: cleanLine(section ?? "") || null };
  if (all) {
    const several = kind === "multi_select" || kind === "checkbox";
    const yesNo =
      all.length === 2 && ["no", "yes"].every((word) => all.some((one) => one.label.toLowerCase() === word));
    return { ...question, kind: several ? "choices" : yesNo ? "yes_no" : "choice", choices: all };
  }
  if (kind === "boolean" || kind === "checkbox") {
    const choices = [
      { label: "Yes", value: "true" },
      { label: "No", value: "false" },
    ];
    return { ...question, kind: "yes_no", choices };
  }
  return { ...question, kind: kind === "date" ? "date" : "text", choices: null };
}

/** The form as it was approved, with the person's changes in it. */
export function linesOf(fields: (FormField | SubmittedField)[], edits: Edit[] = []): Line[] {
  const changed = new Map(edits.map(({ fieldId, value }) => [fieldId, value]));
  return fields.flatMap((field) => {
    if (field.kind === "display" || field.kind === "hidden") return [];
    const value = changed.has(field.fieldId)
      ? valueInWords(field, changed.get(field.fieldId) ?? null)
      : asFilled(field);
    return value ? [{ label: clean(field.label), value }] : [];
  });
}

function asFilled(field: FormField | SubmittedField): string {
  if (field.kind === "file" || field.kind === "cover_letter") {
    const name = cleanLine(field.fileName ?? "");
    if (name) return name;
  }
  return inWords(field.displayValue) || valueInWords(field, field.value);
}

function valueInWords(field: FormField | SubmittedField, value: Edit["value"]): string {
  if (value === null) return "";
  if (typeof value === "boolean") return value ? "Yes" : "No";
  const options = "options" in field ? field.options : undefined;
  return [value]
    .flat()
    .map((one) => clean(options?.find((option) => option.value === String(one))?.label ?? String(one)))
    .join(", ");
}

/**
 * What was approved and what was recorded as it was sent, in one list. The record can miss answers given in the
 * review, so those stay, and where both have a question the record is right.
 */
export function together(approved: Line[], recorded: Line[]): Line[] {
  const left = [...recorded];
  const kept = approved.map((line) => {
    const at = left.findIndex(({ label }) => label === line.label);
    return at < 0 ? line : (left.splice(at, 1)[0] as Line);
  });
  return [...kept, ...left];
}
