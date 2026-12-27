import { expect, test } from "bun:test";
import type { ReviewField } from "@/contract/schema";
import {
  controlFor,
  type Edits,
  editList,
  editsFrom,
  inWords,
  isAnswer,
  isOpen,
  isResume,
  safeLinks,
  sectionsOf,
  valueIn,
  whatChanged,
  withEdit,
  withoutEdit,
} from "./review-form";

const field = (loose: Partial<ReviewField> = {}): ReviewField => ({
  fieldId: "one",
  section: null,
  label: "A question",
  kind: "text",
  value: null,
  shown: null,
  options: null,
  required: true,
  editable: true,
  needsAnswer: false,
  fileName: null,
  removable: false,
  links: [],
  draft: null,
  ...loose,
});
const choices = (count: number) =>
  Array.from({ length: count }, (_, at) => ({ label: `Choice ${at}`, value: `c${at}` }));
const none: Edits = new Map();

test("every kind of the contract gets the control people expect", () => {
  const kinds: [string, number, string][] = [
    ["text", 0, "line"],
    ["textarea", 0, "text"],
    ["cover_letter", 0, "text"],
    ["single_select", 4, "one"],
    ["single_select", 40, "list"],
    ["radio", 3, "one"],
    ["typeahead", 200, "list"],
    ["multi_select", 5, "many"],
    ["checkbox", 0, "tick"],
    ["checkbox", 4, "many"],
    ["boolean", 0, "yes_no"],
    ["date", 0, "date"],
    ["phone", 0, "phone"],
    ["email", 0, "email"],
    ["url", 0, "link"],
    ["file", 0, "file"],
    ["display", 0, "reading"],
  ];
  for (const [kind, count, control] of kinds) {
    expect([kind, count, controlFor({ kind, options: count ? choices(count) : null })]).toEqual([kind, count, control]);
  }
});

test("a letter that goes along as a file is shown as one", () => {
  expect(controlFor({ kind: "cover_letter", options: null, fileName: "letter.pdf" })).toBe("file");
});

test("an upload that may be left out has no value before and after, and is still sent as left out", () => {
  const letter = field({
    kind: "cover_letter",
    fileName: "letter.pdf",
    editable: false,
    removable: true,
    required: false,
  });
  const without = withEdit(none, letter, null);
  expect(isOpen(letter, without)).toBe(false);
  expect(editList([letter], without)).toEqual([{ fieldId: "one", value: null }]);
  expect(editList([letter], withoutEdit(without, "one"))).toEqual([]);
  const resume = field({ kind: "file", fileName: "ada.pdf", editable: false });
  expect(editList([resume], withEdit(none, resume, null))).toEqual([]);
});

test("the resume is told from other files", () => {
  const upload = (label: string) => isResume(field({ kind: "file", label }));
  expect(["Resume", "Resume/CV", "Your CV", "Attach a résumé"].map(upload)).toEqual([true, true, true, true]);
  expect(["Portfolio", "Cover letter", "CVE report"].map(upload)).toEqual([false, false, false]);
});

test("a list that came without its choices, and a kind nobody knows yet, are answered in words", () => {
  for (const kind of ["single_select", "radio", "typeahead", "multi_select", "hologram"]) {
    expect(controlFor({ kind, options: null })).toBe("line");
    expect(controlFor({ kind, options: [] })).toBe("line");
  }
});

test("no and zero are answers, blanks are not", () => {
  for (const value of [false, true, 0, "x", ["a"]]) expect(isAnswer(value)).toBe(true);
  for (const value of [null, "", "  ", [], [""]]) expect(isAnswer(value)).toBe(false);
});

test("a question stays open until it has an answer", () => {
  const asks = field({ needsAnswer: true });
  expect(isOpen(asks, none)).toBe(true);
  expect(isOpen(asks, withEdit(none, asks, " "))).toBe(true);
  expect(isOpen(asks, withEdit(none, asks, "Yes"))).toBe(false);
  const yesNo = field({ kind: "boolean", needsAnswer: true });
  expect(isOpen(yesNo, withEdit(none, yesNo, false))).toBe(false);
});

test("a text with a blank left in it stays open even though it has words", () => {
  const letter = field({ kind: "cover_letter", value: "Dear ____,", needsAnswer: true });
  expect(isOpen(letter, none)).toBe(true);
  // The person read it and says it is right as it is: that is an answer, and it has to be sent as one.
  const kept = withEdit(none, letter, "Dear ____,");
  expect(isOpen(letter, kept)).toBe(false);
  expect(editList([letter], kept)).toEqual([{ fieldId: "one", value: "Dear ____," }]);
});

test("emptying a required answer opens it again, emptying an optional one does not", () => {
  const required = field({ value: "Ada" });
  const optional = field({ value: "Ada", required: false });
  expect(isOpen(required, withEdit(none, required, null))).toBe(true);
  expect(isOpen(optional, withEdit(none, optional, null))).toBe(false);
  expect(valueIn(optional, withEdit(none, optional, null))).toBeNull();
});

test("typing an answer back to what it was is no change", () => {
  const name = field({ value: ["a", "b"], kind: "multi_select", options: choices(2) });
  const changed = withEdit(none, name, ["a"]);
  expect(changed.size).toBe(1);
  expect(withEdit(changed, name, ["a", "b"]).size).toBe(0);
  expect(withoutEdit(changed, "one").size).toBe(0);
  expect([none.size, changed.size]).toEqual([0, 1]);
});

test("only answers to this form that may be changed are sent", () => {
  const fields = [field({ fieldId: "a" }), field({ fieldId: "locked", editable: false }), field({ fieldId: "b" })];
  const edits = editsFrom([
    { fieldId: "b", value: null },
    { fieldId: "locked", value: "x" },
    { fieldId: "gone", value: "x" },
  ]);
  expect(editList(fields, edits)).toEqual([{ fieldId: "b", value: null }]);
});

test("answers read in the words of the form and never as codes", () => {
  const select = field({ kind: "single_select", options: choices(3), value: "c1", shown: "Choice 1" });
  expect(inWords(select, "c1")).toBe("Choice 1");
  expect(inWords(select, "c2")).toBe("Choice 2");
  expect(inWords(field({ kind: "multi_select", options: choices(3) }), ["c0", "c2"])).toBe("Choice 0, Choice 2");
  expect(inWords(field({ value: "DE", shown: "Germany" }), "DE")).toBe("Germany");
  expect(inWords(field({ value: "DE", shown: "Germany" }), "Austria")).toBe("Austria");
  expect([true, false, null, 0].map((value) => inWords(field(), value))).toEqual(["Yes", "No", "", "0"]);
});

test("the form keeps the company's order, cut where the section changes", () => {
  const at = (fieldId: string, section: string | null) => field({ fieldId, section });
  const cut = sectionsOf([at("a", "You"), at("b", "You"), at("c", null), at("d", "You")]);
  expect(cut.map(({ name, fields }) => [name, fields.map((one) => one.fieldId).join("")])).toEqual([
    ["You", "ab"],
    [null, "c"],
    ["You", "d"],
  ]);
});

test("a company's link opens only when it is a plain secure address", () => {
  const urls = ["https://example.com/privacy", "javascript:alert(1)", "http://example.com", "data:text/html,x", "nope"];
  const links = urls.map((url) => ({ label: "Read", url }));
  expect(safeLinks(links).map(({ url }) => url)).toEqual(["https://example.com/privacy"]);
});

test("after the form changed, only questions that are really new are called new", () => {
  const before = [
    field({ fieldId: "1", label: "Name" }),
    field({ fieldId: "2", label: "Notice", options: choices(2) }),
  ];
  const after = [
    field({ fieldId: "9", label: "Name", value: "Ada" }),
    field({ fieldId: "2", label: "Notice", options: choices(3) }),
    field({ fieldId: "3", label: "On call?" }),
  ];
  const { added, gone } = whatChanged(before, after);
  expect(added.map(({ label }) => label)).toEqual(["Notice", "On call?"]);
  expect(gone.map(({ label }) => label)).toEqual(["Notice"]);
});
