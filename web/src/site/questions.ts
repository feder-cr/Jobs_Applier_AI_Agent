// The questions of an application that goes out without a review, answered with the same controls as the review.
import type { AnswersInput, Question, ReviewField } from "@/contract/schema";
import { isAnswer, type Value } from "./review-form";

const KINDS: Record<Question["kind"], string> = {
  text: "textarea",
  choice: "single_select",
  choices: "multi_select",
  yes_no: "boolean",
  date: "date",
};

export function askedAs({
  questionId,
  kind,
  choices,
}: Question): Pick<ReviewField, "fieldId" | "kind" | "options" | "required"> {
  // A yes or no with the company's own words for it is a choice between those words.
  const plainYesNo = kind === "yes_no" && !choices?.length;
  return {
    fieldId: questionId,
    kind: kind === "yes_no" && !plainYesNo ? KINDS.choice : KINDS[kind],
    options: plainYesNo ? null : choices,
    required: true,
  };
}

/** The answers as they are sent, or the first question that has none: the company takes all of them at once. */
export function answersFor(
  questions: Question[],
  given: ReadonlyMap<string, Value>,
): { answers: AnswersInput["answers"] } | { missing: string } {
  const answers: AnswersInput["answers"] = [];
  for (const { questionId } of questions) {
    const value = given.get(questionId) ?? null;
    if (value === null || !isAnswer(value)) return { missing: questionId };
    if (typeof value === "boolean") answers.push({ questionId, value: value ? "Yes" : "No" });
    else answers.push({ questionId, value: Array.isArray(value) ? value : String(value).trim() });
  }
  return { answers };
}
