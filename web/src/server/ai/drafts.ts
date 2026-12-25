// Answers an AI proposes for the employer's form. They stand beside the question with what they are based on, and are
// sent only when the person makes one of them their own answer.
import { ApiError } from "../../contract/errors";
import type { ReviewField } from "../../contract/schema";
import { readReview } from "../applications/review";
import { open, seal } from "../crypto";
import { db } from "../db";
import type { Person } from "../keys";
import { clean } from "../text";

export interface AnswerDraft {
  fieldId: string;
  value: string | string[];
  basis: string;
}
type Draft = NonNullable<ReviewField["draft"]>;

/** Whether a draft can stand beside this question at all. */
export const takesDraft = ({ editable, kind }: ReviewField) =>
  editable && !["file", "cover_letter", "display"].includes(kind);

export async function saveAnswerDrafts(person: Person, applicationId: string, drafts: AnswerDraft[]) {
  const { application, fields } = await readReview(person, applicationId);
  const { good, problems } = checkDrafts(fields, drafts);
  if (problems.length > 0) {
    throw new ApiError(422, "wrong_drafts", "Some of these answers do not fit the form, so none was saved.", {
      problems,
    });
  }
  return keepDrafts(person, application.applicationId, good);
}

export function checkDrafts(fields: ReviewField[], drafts: AnswerDraft[]) {
  const good: AnswerDraft[] = [];
  const problems: { fieldId: string; message: string }[] = [];
  for (const { fieldId, value, basis } of drafts) {
    const field = fields.find((one) => one.fieldId === fieldId);
    const wrong = (message: string) => problems.push({ fieldId, message });
    if (!field || !takesDraft(field)) wrong("There is no question with this id that takes an answer.");
    else if (!clean(basis)) wrong("Say what this answer is based on.");
    else {
      const fitting = asTheFormTakesIt(field, value);
      if (fitting === null) {
        wrong(field.options ? "Choose from the options of this question." : "This is no answer to this question.");
      } else good.push({ fieldId, value: fitting, basis: clean(basis) });
    }
  }
  return { good, problems };
}

/** An AI often gives the words of a choice and not its value. Null when it is neither. */
function asTheFormTakesIt({ kind, options }: ReviewField, value: string | string[]): string | string[] | null {
  const given = [value].flat().map(clean).filter(Boolean);
  const [first] = given;
  if (first === undefined) return null;
  const alike = (one: string, other: string) => one.toLowerCase() === other.toLowerCase();
  if (options) {
    const chosen = given.map(
      (one) => options.find((option) => option.value === one) ?? options.find((option) => alike(option.label, one)),
    );
    const values = chosen.flatMap((option) => (option ? [option.value] : []));
    if (values.length < given.length) return null;
    if (kind === "multi_select" || kind === "checkbox") return [...new Set(values)];
    return values.length === 1 ? (values[0] as string) : null;
  }
  if (given.length > 1) return null;
  if (kind === "boolean" || kind === "checkbox") {
    if (alike(first, "yes") || alike(first, "true")) return "true";
    return alike(first, "no") || alike(first, "false") ? "false" : null;
  }
  return first;
}

export async function keepDrafts(person: Person, applicationId: string, drafts: AnswerDraft[]) {
  const latest = new Map(drafts.map((draft) => [draft.fieldId, draft]));
  const sealed = [...latest.values()].map(({ value, basis }) =>
    seal("answer-draft", person.id, JSON.stringify({ value, basis } satisfies Draft)),
  );
  await db().query(
    `INSERT INTO answer_drafts (application_id, field_id, content)
     SELECT $1, * FROM unnest($2::text[], $3::bytea[])
     ON CONFLICT (application_id, field_id) DO UPDATE SET content = excluded.content`,
    [applicationId, [...latest.keys()], sealed],
  );
  return { saved: latest.size };
}

/** The answers proposed for the form of this application, by field id. */
export async function answerDraftsFor(person: Person, applicationId: string): Promise<Map<string, Draft>> {
  const { rows } = await db().query<{ field_id: string; content: Buffer }>(
    `SELECT field_id, content FROM answer_drafts JOIN applications ON applications.id = application_id
     WHERE application_id = $2 AND person_id = $1`,
    [person.id, applicationId],
  );
  return new Map(
    rows.map(({ field_id, content }) => [field_id, JSON.parse(open("answer-draft", person.id, content).toString())]),
  );
}
