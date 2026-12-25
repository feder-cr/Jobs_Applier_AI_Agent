import { expect, test } from "bun:test";
import type { ReviewField } from "@/contract/schema";
import { inOrder, isLong } from "./order";

const field = (fieldId: string, needsAnswer = false) => ({ fieldId, needsAnswer }) as ReviewField;
const ids = (fields: ReviewField[]) => fields.map(({ fieldId }) => fieldId).join("");

test("what is left to the person comes first, each part in the company's order", () => {
  const form = [field("a"), field("b", true), field("c"), field("d", true)];
  const { asks, rest } = inOrder(form, new Set());
  expect([ids(asks), ids(rest)]).toEqual(["bd", "ac"]);
});

test("an answer the company sent back joins the questions, and every line is shown once", () => {
  const form = [field("a"), field("b", true), field("c")];
  const { asks, rest } = inOrder(form, new Set(["a", "gone"]));
  expect([ids(asks), ids(rest)]).toEqual(["ab", "c"]);
});

test("only a text stands under its question, and every other answer beside it", () => {
  expect(isLong("Ada")).toBe(false);
  expect(isLong("Oranienstr. 1\n10999 Berlin")).toBe(true);
  expect(isLong("I have built systems that move freight. ".repeat(4))).toBe(true);
});
