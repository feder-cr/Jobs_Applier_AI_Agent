import { expect, test } from "bun:test";
import { factsOf } from "./resume-facts";

const facts = (lines: string[], links: string[] = []) => factsOf({ text: lines.join("\n"), links });

test("names in capitals, with particles, and beside a title", () => {
  expect(facts(["JANE O'NEILL-DOE"])).toMatchObject({ firstName: "Jane", lastName: "O'Neill-Doe" });
  expect(facts(["Pieter van der Berg"])).toMatchObject({ firstName: "Pieter", lastName: "van der Berg" });
  expect(facts(["Resume", "Jane Doe | Backend Engineer"])).toMatchObject({ firstName: "Jane", lastName: "Doe" });
  expect(facts(["Senior Backend Engineer", "Work Experience"]).firstName).toBeUndefined();
});

test("links behind words are found, and other people's pages are left alone", () => {
  const links = [
    "mailto:jane.doe@example.com",
    "https://www.linkedin.com/in/jane-doe-example",
    "https://github.com/jane-doe-example/some-project",
    "https://github.com/jane-doe-example",
    "https://jane-doe.example.com/",
  ];
  expect(facts(["Jane Doe"], links)).toMatchObject({
    email: "jane.doe@example.com",
    linkedin: "https://www.linkedin.com/in/jane-doe-example",
    github: "https://github.com/jane-doe-example",
    website: "https://jane-doe.example.com",
  });
});

test("an address cut off at the end of its line is not suggested", () => {
  const cut = facts(["Ada Rossi", "Berlin | linkedin.com/in/ada-rossi-", "example | github.com/ada-rossi-example"]);
  expect(cut.linkedin).toBeUndefined();
  expect(cut.github).toBe("https://github.com/ada-rossi-example");
});

test("a period is no phone number, and neither is one far down the page", () => {
  const page = ["Jane Doe", "2017 - 2020", ...Array(20).fill("A line of text"), "Referee: +1 312 555 0147"];
  expect(facts(page).phone).toBeUndefined();
});

test("titles come from the lines with dates, newest first, each once", () => {
  const page = [
    "Jane Doe",
    "Staff Nurse at Example Clinic",
    "03/2021 – present",
    "Staff Nurse, Example Hospital, 2018 - 2021",
    "- Trained as an engineer on the side, 2016 - 2018",
    "Example School | Teacher | Jan 2012 to Dec 2016",
  ];
  expect(facts(page).titles).toEqual(["Staff Nurse", "Teacher"]);
});

test("a line made to be slow costs no time", () => {
  for (const piece of ["a", "a-", "a.", "jan", "2020 ", "+1 ", ".,"]) {
    const line = piece.repeat(200_000 / piece.length);
    const pages = [line, `${line.slice(0, 990)}\n`.repeat(200), `linkedin.com/in/${line}x`];
    for (const page of pages) {
      const from = performance.now();
      factsOf({ text: page, links: [`mailto:${page}`, page] });
      expect(performance.now() - from).toBeLessThan(500);
    }
  }
});
