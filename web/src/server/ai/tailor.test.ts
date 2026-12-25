import { expect, test } from "bun:test";
import type { Outputs } from "../../ai-tasks/tasks";
import { nurse } from "../../resume/samples";
import { checkTailored } from "../../resume/tailored";
import { fitted } from "./tailor";

const nothing: Outputs["tailor_resume"] = { headline: "", summary: "", work: [], skills: [], projects: [] };
const [first = "", second = "", third = ""] = nurse.work[0]?.highlights ?? [];

test("an answer that chooses nothing leaves the resume as it is", () => {
  expect(fitted(nurse, nothing)).toEqual(nurse);
});

test("lines are chosen by number, put in order and reworded, and everything else stays", () => {
  const fits = fitted(nurse, {
    ...nothing,
    headline: "Staff Nurse",
    work: [
      {
        job: 1,
        lines: [
          { line: 3, text: "Train new nurses on sepsis screening. 14 have finished." },
          { line: 1, text: first },
          { line: 3, text: "Once more." },
          { line: 9, text: "Ran the hospital." },
        ],
      },
      { job: 7, lines: [{ line: 1, text: "Was the mayor of Austin." }] },
    ],
    skills: [
      { group: 2, keywords: ["epic", "Cobol"] },
      { group: 1, keywords: ["Wound care", "Triage"] },
    ],
  });
  expect(fits.basics).toEqual({ ...nurse.basics, label: "Staff Nurse" });
  expect(fits.work[0]?.highlights).toEqual(["Train new nurses on sepsis screening. 14 have finished.", first]);
  expect(fits.work[1]).toEqual(nurse.work[1] as (typeof nurse.work)[number]);
  expect(fits.skills).toEqual([
    { name: "Systems", keywords: ["Epic"] },
    { name: "Clinical", keywords: ["Wound care", "Triage"] },
  ]);
  expect(fits.education).toEqual(nurse.education);
  expect(checkTailored(nurse, fits)).toEqual([]);
});

test("words that say more than the resume does give way to the person's own", () => {
  const fits = fitted(nurse, {
    ...nothing,
    headline: "Chief Physician",
    summary: "Award-winning surgeon from Harvard with 20 years in Kubernetes.",
    work: [
      {
        job: 1,
        lines: [
          { line: 2, text: "Cut the median time from door to first medication from 28 to 7 minutes." },
          { line: 1, text: "Triage up to 40 patients a shift in an emergency department." },
          { line: 3, text: "x".repeat(1001) },
        ],
      },
    ],
  });
  expect(fits.basics).toEqual(nurse.basics);
  expect(fits.work[0]?.highlights).toEqual([
    second,
    "Triage up to 40 patients a shift in an emergency department.",
    third,
  ]);
  expect(checkTailored(nurse, fits)).toEqual([]);
});

test("a job stays as it was when two new lines come from one old one", () => {
  const fits = fitted(nurse, {
    ...nothing,
    work: [
      {
        job: 1,
        lines: [
          { line: 1, text: "Train new nurses on sepsis screening." },
          { line: 3, text: "Train new nurses at Kubernetes." },
        ],
      },
    ],
  });
  expect(checkTailored(nurse, fits)).toEqual([]);
  expect(fits.work[0]?.highlights).toContain(first);
  expect(fits.work[0]?.highlights).toContain(third);
});
