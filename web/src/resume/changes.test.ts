import { expect, test } from "bun:test";
import type { ResumeDocument } from "@/contract/schema";
import { changeKey, changesBetween, withoutChanges, wordChanges } from "./changes";
import { emptyDocument } from "./document";
import { engineer, nurse } from "./samples";

const change = (base: ResumeDocument, edit: (copy: ResumeDocument) => void) => {
  const copy = structuredClone(base);
  edit(copy);
  return changesBetween(base, copy);
};
type Job = ResumeDocument["work"][number];
const lines = (document: ResumeDocument, at: number) => (document.work[at] as Job).highlights;
const [triage = "", orders = "", nurses = ""] = lines(nurse, 0);

test("nothing changed, nothing listed", () => {
  expect(changesBetween(nurse, structuredClone(nurse))).toEqual([]);
});

test("a line in other words is shown with the line it was", () => {
  const after = "Triage of up to 40 patients a shift.";
  expect(change(nurse, (copy) => lines(copy, 0).splice(0, 1, after))).toEqual([
    { path: "work.0.highlights.0", before: triage, after },
  ]);
});

test("a line left out has no after, a new one no before", () => {
  expect(change(nurse, (copy) => lines(copy, 0).shift())).toEqual([
    { path: "work.0.highlights.0", before: triage, after: null },
  ]);
  const after = "Speak at the regional meeting of emergency teams.";
  expect(change(nurse, (copy) => lines(copy, 0).splice(1, 0, after))).toEqual([
    { path: "work.0.highlights.1", before: null, after },
  ]);
});

test("another order is one change with the lines before and after", () => {
  const changes = change(nurse, (copy) => {
    if (copy.work[0]) copy.work[0].highlights = [nurses, "Triage of up to 40 patients a shift."];
  });
  expect(changes).toEqual([
    { path: "work.0.highlights", before: `${triage}\n${nurses}`, after: `${nurses}\n${triage}` },
    { path: "work.0.highlights.1", before: triage, after: "Triage of up to 40 patients a shift." },
    { path: "work.0.highlights.1", before: orders, after: null },
  ]);
});

test("each new line gets the old line it has the most of", () => {
  const changes = change(engineer, (copy) => {
    const [job] = copy.work;
    // The second one has words of both old lines, and the first has only one it can come from.
    if (job) job.highlights = ["Mentor three engineers.", "Raised API availability to 99.95% with three engineers."];
  });
  const from = Object.fromEntries(changes.map(({ before, after }) => [after ?? before, before]));
  expect(from["Mentor three engineers."]).toStartWith("Mentor three engineers;");
  expect(from["Raised API availability to 99.95% with three engineers."]).toStartWith("Raised API");
});

test("of two old lines that are alike, the more alike one counts, wherever it stood", () => {
  const base = structuredClone(nurse);
  const [short, long] = ["Ran the wound care workshop.", "Ran the wound care workshop for the night team."];
  if (base.work[1]) base.work[1].highlights = [short, long];
  const after = "Wound care workshop for the night team.";
  expect(change(base, (copy) => lines(copy, 1).splice(0, 2, after))).toEqual([
    { path: "work.1.highlights.0", before: long, after },
    { path: "work.1.highlights.0", before: short, after: null },
  ]);
});

test("skills are one line for each group", () => {
  const changes = change(nurse, (copy) => {
    const [, systems] = copy.skills;
    systems?.keywords.reverse();
  });
  expect(changes).toEqual([{ path: "skills.1.keywords", before: "Epic, Pyxis", after: "Pyxis, Epic" }]);
});

test("what a person edits freely is listed too", () => {
  const changes = change(nurse, (copy) => {
    copy.basics.summary = null;
    copy.basics.location.city = "Dallas";
    copy.certificates.pop();
    if (copy.work[1]) copy.work[1].position = "Charge Nurse";
    copy.languages.push({ language: "French", fluency: "Basic" });
  });
  expect(changes).toEqual([
    { path: "basics.summary", before: nurse.basics.summary, after: null },
    { path: "basics.location.city", before: "Austin", after: "Dallas" },
    { path: "work.1.position", before: "Staff Nurse", after: "Charge Nurse" },
    {
      path: "certificates.1",
      before: "Registered Nurse License, Texas Board of Nursing, 2018-07",
      after: null,
    },
    { path: "languages.2", before: null, after: "French, Basic" },
  ]);
  expect(changesBetween(emptyDocument(), nurse).every(({ before }) => before === null)).toBe(true);
  expect(changesBetween(nurse, emptyDocument()).every(({ after }) => after === null)).toBe(true);
});

test("word by word: what went, what came and what stayed", () => {
  const before = "Triage up to 40 patients a shift.";
  const after = "Triage of up to 40 patients per shift.";
  const pieces = wordChanges({ before, after });
  expect(pieces).toEqual([
    { kind: "same", text: "Triage " },
    { kind: "added", text: "of " },
    { kind: "same", text: "up to 40 patients " },
    { kind: "removed", text: "a " },
    { kind: "added", text: "per " },
    { kind: "same", text: "shift." },
  ]);
  const without = (kind: string) =>
    pieces
      .filter((piece) => piece.kind !== kind)
      .map(({ text }) => text)
      .join("");
  expect([without("added"), without("removed")]).toEqual([before, after]);
  expect(wordChanges({ before: null, after: "New." })).toEqual([{ kind: "added", text: "New." }]);
  expect(wordChanges({ before: "Old.", after: null })).toEqual([{ kind: "removed", text: "Old." }]);
  // Two texts too long to compare are shown whole.
  expect(wordChanges({ before: "a ".repeat(2000), after: "b ".repeat(2000) })).toHaveLength(2);
});

/** The engineer's resume with a change of every kind. */
const rewritten = () => {
  const copy = structuredClone(engineer);
  const [first, second, third] = copy.work as [Job, Job, Job];
  copy.basics.summary = "Backend engineer with nine years in payments and logistics.";
  first.highlights = [first.highlights[2], "Mentor three engineers.", first.highlights[0]] as string[];
  second.highlights.pop();
  third.highlights.reverse();
  copy.skills = copy.skills.toReversed().slice(0, 2);
  copy.skills[0]?.keywords.pop();
  copy.projects = [];
  return copy;
};

test("each change can be dropped, all of them give the old resume, and none the new one", () => {
  const after = rewritten();
  const changes = changesBetween(engineer, after);
  const keys = changes.map(changeKey);
  expect(new Set(keys).size).toBe(changes.length);
  expect(changes.length).toBeGreaterThan(8);
  expect(withoutChanges(engineer, after, new Set())).toEqual(after);
  expect(withoutChanges(engineer, after, new Set(keys))).toEqual(engineer);
  for (const [at, key] of keys.entries()) {
    const left = changesBetween(engineer, withoutChanges(engineer, after, new Set([key])));
    const same = (one: (typeof changes)[number]) =>
      one.before === changes[at]?.before && one.after === changes[at]?.after;
    expect([key, left.some(same)]).toEqual([key, false]);
  }
});

test("a dropped line goes back between its neighbors, and the rest stays new", () => {
  const after = structuredClone(nurse);
  if (after.work[0]) after.work[0].highlights = ["Triage of up to 40 patients a shift.", nurses];
  const kept = withoutChanges(nurse, after, new Set(["-work.0.highlights.1"]));
  expect(lines(kept, 0)).toEqual(["Triage of up to 40 patients a shift.", orders, nurses]);
  expect(lines(withoutChanges(nurse, after, new Set(["+work.0.highlights.0"])), 0)).toEqual([triage, nurses]);
});

test("with nothing dropped the new resume is left as it is being typed", () => {
  const typing = { ...engineer, basics: { ...engineer.basics, summary: "I ship " } };
  expect(withoutChanges(nurse, typing, new Set())).toBe(typing);
});
