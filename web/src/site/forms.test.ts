// The small rules behind the forms: details, first steps, and questions outside a review.
import { expect, test } from "bun:test";
import { answersInput, type Details, type Question } from "@/contract/schema";
import { countryName } from "@/server/places";
import { countries } from "./countries";
import { mistakesIn, PERMITS, permitOf, tidy } from "./details";
import { answersFor, askedAs } from "./questions";
import { controlFor } from "./review-form";
import { currentStep } from "./start-steps";

const details: Details = {
  firstName: " Ada ",
  lastName: "Rossi",
  email: "ada@example.com",
  phone: "+1 312 555 0142",
  country: "US",
  postalCode: "60601",
  city: " ",
  state: null,
  linkedin: "linkedin.com/in/ada-example",
  github: "http://github.com/ada-example",
  website: "",
  workAuthorizations: [],
};

test("details are kept without blanks, and a link works however it was typed", () => {
  expect(tidy(details)).toMatchObject({
    firstName: "Ada",
    city: null,
    linkedin: "https://linkedin.com/in/ada-example",
    github: "http://github.com/ada-example",
    website: null,
  });
});

test("what the server finds wrong lands on its field", () => {
  const fields = {
    "details.phone": "Too short.",
    "workAuthorizations.0.country": "Which one?",
    email: "Not one.",
    x: 3,
  };
  expect(mistakesIn({ fields })).toEqual({
    phone: "Too short.",
    workAuthorizations: "Which one?",
    email: "Not one.",
  });
  expect(mistakesIn({})).toEqual({});
});

test("each way to say where one may work is read back as the same one", () => {
  for (const { key, ...permit } of PERMITS) expect(permitOf(permit)).toBe(key);
  expect(permitOf({ authorized: false, needsSponsorship: false })).toBe("no");
});

test("every country has a name, and only one", () => {
  const all = countries();
  expect(all).toHaveLength(243);
  expect(new Set(all.map(({ code }) => code)).size).toBe(243);
  expect(all.every(({ code, name }) => name !== code)).toBe(true);
});

test("a postal code is asked for only where there are any, and the server knows every country offered", () => {
  const all = countries();
  const without = all.filter(({ postalCodes }) => !postalCodes).map(({ name }) => name);
  expect(without).toContain("United Arab Emirates");
  expect(without).not.toContain("Germany");
  expect(all.filter(({ code }) => countryName(code) === null)).toEqual([]);
});

test("setting up goes on at the first thing missing, or at the one asked for", () => {
  const ready = { resume: true, details: false };
  expect(currentStep(ready)).toBe("details");
  expect(currentStep(ready, "resume")).toBe("resume");
  expect(currentStep(ready, "payment")).toBe("details");
  expect(currentStep({ resume: true, details: true })).toBeNull();
});

const ask = (kind: Question["kind"], choices: Question["choices"] = null): Question => ({
  questionId: kind,
  label: "?",
  kind,
  choices,
  context: null,
});

test("a question outside a review gets the control its kind asks for", () => {
  const two = ["a", "b"].map((value) => ({ label: value.toUpperCase(), value }));
  const control = (question: Question) => controlFor(askedAs(question));
  expect(control(ask("text"))).toBe("text");
  expect(control(ask("choice", two))).toBe("one");
  expect(control(ask("choices", two))).toBe("many");
  expect(control(ask("yes_no"))).toBe("yes_no");
  expect(control(ask("yes_no", two))).toBe("one");
  expect(control(ask("date"))).toBe("date");
});

test("the answers go together or not at all", () => {
  const questions = [ask("yes_no"), ask("choices"), ask("text")];
  const given = new Map<string, string | boolean | string[]>([
    ["yes_no", false],
    ["choices", ["a"]],
  ]);
  expect(answersFor(questions, given)).toEqual({ missing: "text" });
  const ready = answersFor(questions, new Map([...given, ["text", " Two years. "]]));
  expect(answersInput.parse(ready)).toEqual({
    answers: [
      { questionId: "yes_no", value: "No" },
      { questionId: "choices", value: ["a"] },
      { questionId: "text", value: "Two years." },
    ],
  });
});
