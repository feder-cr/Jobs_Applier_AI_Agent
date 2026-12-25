import type { ReviewField } from "@/contract/schema";

/**
 * The order a form is read in: what was left to the person or came back from the company first, then what is filled in.
 * A question keeps its place once it is answered, so nothing moves under their hands.
 */
export function inOrder(fields: ReviewField[], returned: ReadonlySet<string>) {
  const isTheirs = ({ needsAnswer, fieldId }: ReviewField) => needsAnswer || returned.has(fieldId);
  return { asks: fields.filter(isTheirs), rest: fields.filter((field) => !isTheirs(field)) };
}

/** Whether an answer is a text, which stands under its question at full width and not beside it in one line. */
export const isLong = (words: string) => words.length > 120 || words.includes("\n");
