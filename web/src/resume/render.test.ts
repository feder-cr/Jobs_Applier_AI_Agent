import { expect, test } from "bun:test";
import { Font } from "@react-pdf/renderer";
import { getDocumentProxy } from "unpdf";
import type { ResumeDocument, ResumeLook } from "@/contract/schema";
import { cleanDocument, emptyDocument, labels, month, texts } from "./document";
import { readResume } from "./read";
import { renderResume } from "./render";
import { buyer, engineer, nurse, scripts } from "./samples";

const TEMPLATES = ["classic", "modern", "compact", "timeline"] as const;
const PAPERS = { letter: [612, 792], a4: [595, 842] } as const;
const look = (template: ResumeLook["template"], paper: ResumeLook["paper"] = "letter"): ResumeLook => ({
  template,
  paper,
  language: "en",
});

/** The text of each page in the order of the file, which is the order in which most programs read it. */
const pagesOf = async (pdf: Uint8Array) => {
  const file = await getDocumentProxy(pdf.slice(), { verbosity: 0 });
  return Promise.all(
    Array.from({ length: file.numPages }, async (_, at) => {
      const page = await file.getPage(at + 1);
      const { items } = await page.getTextContent();
      const pieces = items.flatMap((item) => ("str" in item ? [item.str + (item.hasEOL ? "\n" : "")] : []));
      const links = (await page.getAnnotations()).flatMap(({ unsafeUrl }) => (unsafeUrl ? [unsafeUrl as string] : []));
      return { size: page.view.slice(2).map(Math.round), text: pieces.join(""), links };
    }),
  );
};
/** Text without its spaces: a line may break anywhere between two words. */
const tight = (text: string) => text.replace(/\s+/g, "");
const textOf = async (document: ResumeDocument, how: ResumeLook) =>
  tight((await pagesOf(await renderResume(document, how))).map(({ text }) => text).join(""));

const people = { nurse, engineer, buyer };
const all = TEMPLATES.flatMap((template) =>
  (["letter", "a4"] as const).flatMap((paper) =>
    (["nurse", "engineer", "buyer"] as const).map((who) => ({ who, template, paper })),
  ),
);

const drawn = new Map<string, Promise<Uint8Array>>();
/** Drawn once for all the tests that look at it. */
const draw = ({ who, template, paper }: (typeof all)[number]) => {
  const key = `${who} ${template} ${paper}`;
  const language = who === "buyer" ? "de" : "en";
  const pdf = drawn.get(key) ?? renderResume(people[who], { template, paper, language });
  drawn.set(key, pdf);
  return pdf;
};

test.each(all)("$who, $template, $paper: everything is there, in reading order", async ({ who, template, paper }) => {
  const person = people[who];
  const language = who === "buyer" ? "de" : "en";
  const pdf = await draw({ who, template, paper });
  const pages = await pagesOf(pdf);
  expect(pdf.length).toBeLessThan(60_000);
  expect(pages.length).toBeLessThanOrEqual(who === "engineer" ? 2 : 1);
  for (const { size } of pages) expect(size).toEqual([...PAPERS[paper]]);

  const text = tight(pages.map((page) => page.text).join(""));
  const at = (part: string, from = 0) => {
    const found = text.indexOf(tight(part), from);
    if (found < 0) throw new Error(`“${part}” is not in the text after ${from}: ${text.slice(from, from + 200)}`);
    return found;
  };
  // Who it is comes first, where every reader looks.
  const { name, email, phone } = person.basics;
  for (const part of [name, email, phone]) expect(at(part ?? "")).toBeLessThan(300);
  // A job is its title, its employer, its dates and its points, one job after the other.
  let last = at(labels[language].work);
  for (const job of person.work) {
    const title = at(job.position, last);
    const employer = at(job.name, title);
    const dates = at(month(job.startDate, language), title);
    expect(Math.max(employer, dates) - title).toBeLessThan(140);
    last = Math.max(employer, dates);
    for (const point of job.highlights) last = at(point, last);
  }
  for (const [path, value] of texts({ ...person, basics: { ...person.basics, profiles: [] } }))
    if (!/[dD]ate$|countryCode$|url$/.test(path)) at(value);
});

test.each(all)("$who, $template, $paper: a reader finds every field again", async (sample) => {
  const read = await readResume(await draw(sample));
  const plain = (document?: ResumeDocument) =>
    Object.fromEntries(texts(document).map(([path, text]) => [path, text.replace(/^https?:\/\/(www\.)?/, "")]));
  expect(plain(read?.document)).toEqual(plain(people[sample.who]));
});

test.each(scripts.map((person) => ({ name: person.basics.name, person })))(
  "$name is printed as written, or refused",
  async ({ name, person }) => {
    let printed = 0;
    for (const template of TEMPLATES) {
      const text = await textOf(person, look(template)).catch((error) => {
        expect(error.code).toBe("cannot_print");
        return null;
      });
      if (!text) continue;
      printed++;
      for (const part of [name, ...(person.work[0]?.highlights ?? [])]) expect(text).toContain(tight(part));
    }
    expect(printed).toBeGreaterThanOrEqual(3);
  },
);

test.each(TEMPLATES)("%s refuses a character it has no letter for, by name", async (template) => {
  const person = structuredClone(nurse);
  person.basics.name = "Dana 李 Whitlock";
  person.work[0]?.highlights.push("Won “Nurse of the month” 🏆");
  expect(renderResume(person, look(template))).rejects.toMatchObject({
    status: 422,
    code: "cannot_print",
    message: expect.stringContaining("李 🏆"),
    extra: { characters: ["李", "🏆"] },
  });
});

test("the fonts have no kerning and no joined letters, which readers take for spaces and signs", async () => {
  await renderResume(nurse, look("classic"));
  const families = Font.getRegisteredFonts();
  for (const template of TEMPLATES)
    for (const { data } of families[template]?.sources ?? []) {
      const features = (data as { availableFeatures?: string[] } | null)?.availableFeatures;
      if (features) expect(features.filter((name) => /kern|liga|clig|dlig|calt/.test(name))).toEqual([]);
    }
  const text = await textOf({ ...nurse, basics: { ...nurse.basics, name: "Avo Fifield Tofflé" } }, look("classic"));
  expect(text).toStartWith("AvoFifieldTofflé");
});

test("no page ends on a heading or on the head of a job, wherever the page breaks", async () => {
  const [job, other] = nurse.work;
  const [school] = nurse.education;
  if (!job || !other || !school) throw new Error("The nurse has two jobs and a school.");
  const heads = /(Experience|Education|Skills|Certifications|Languages|Nurse|TX|Present|Apr 2021)$/;
  const ends = new Set<string>();
  // One line more each time, so that the page ends once at every line of what comes after the first job.
  for (let count = 13; count <= 32; count++) {
    const highlights = Array.from({ length: count }, (_, line) => `Did the thing number ${line} well.`);
    // A tall one: its heading has room on the page long after it has not.
    const education = [{ ...school, institution: "Example State University ".repeat(12) }];
    const person = { ...nurse, work: [{ ...job, highlights }, other], education };
    for (const template of ["classic", "timeline"] as const) {
      const [page, next] = await pagesOf(await renderResume(person, look(template)));
      if (!next) continue;
      expect(page?.text.trimEnd()).not.toMatch(heads);
      ends.add(page?.text.trimEnd().slice(-12) ?? "");
    }
  }
  expect(ends.size).toBeGreaterThan(9);
}, 20_000);

test("what is taller than a page goes on over the next one, to its last word", async () => {
  const words = (count: number) => Array.from({ length: count }, (_, at) => `word${at}`).join(" ");
  const person: ResumeDocument = {
    ...nurse,
    work: [
      ...nurse.work,
      { ...engineer.work[0], highlights: Array(10).fill(words(120)) } as (typeof nurse.work)[number],
    ],
    skills: [{ name: "Everything", keywords: Array.from({ length: 60 }, (_, at) => `${words(30)} skill${at}`) }],
  };
  for (const template of TEMPLATES) {
    const text = await textOf(person, look(template));
    expect(text.split("word119").length - 1).toBe(10);
    for (const keyword of person.skills[0]?.keywords ?? []) expect(text).toContain(tight(keyword));
  }
});

test("a word wider than the page is broken and not cut off", async () => {
  const person = structuredClone(nurse);
  person.basics.summary = `${"abcdefghij".repeat(40)}end`;
  for (const template of TEMPLATES) expect(await textOf(person, look(template))).toContain(person.basics.summary);
});

test("a resume far too long is refused before any work is done", async () => {
  const person = structuredClone(engineer);
  person.work = Array(30).fill({ ...engineer.work[0], highlights: Array(20).fill("a".repeat(999)) });
  const start = performance.now();
  expect(renderResume(person, look("classic"))).rejects.toMatchObject({ status: 422, code: "resume_too_long" });
  expect(performance.now() - start).toBeLessThan(200);
});

test("an empty resume and a half-written one are drawn too", async () => {
  for (const template of TEMPLATES) {
    expect(await pagesOf(await renderResume(emptyDocument(), look(template)))).toHaveLength(1);
    const half = { ...emptyDocument(), work: [{ ...engineer.work[0], name: "", highlights: [], startDate: null }] };
    expect(await textOf(half as ResumeDocument, look(template))).toContain("SeniorBackendEngineer");
  }
});

test("the same resume is the same file, and any other is not", async () => {
  const [one, other] = [await renderResume(nurse, look("modern")), await renderResume(nurse, look("modern"))];
  expect(Buffer.compare(one, other)).toBe(0);
  expect(Buffer.compare(one, await renderResume(nurse, look("modern", "a4")))).not.toBe(0);
});

test("links lead to the web, to mail and to the phone, and nowhere else", async () => {
  const person = structuredClone(engineer);
  person.basics.url = "javascript:alert(1)";
  person.basics.profiles.push({ network: "Files", url: "file:///etc/passwd" });
  if (person.projects[0]) person.projects[0].url = "example.com/ledgerfmt";
  for (const template of TEMPLATES) {
    const links = (await pagesOf(await renderResume(person, look(template)))).flatMap((page) => page.links);
    expect(links).toContain("mailto:zofia.wojcik@example.com");
    expect(links).toContain("https://github.com/example-zofia");
    expect(links).toContain("https://example.com/ledgerfmt");
    expect(links.join()).not.toMatch(/javascript|passwd/);
    expect(links.filter((link) => !/^(https:\/\/|mailto:|tel:\+?\d)/.test(link))).toEqual([]);
  }
});

test("what a paste leaves behind is cleaned, and the words stay", () => {
  const pasted = structuredClone(nurse);
  pasted.basics.name = "\u200bDana\u00a0 Whit\u00adlock\ufeff";
  pasted.basics.summary = "Certi\ufb01ed e\u0301quipe,\n\ttwo\u2011way \u{e001}radio";
  const { name, summary } = cleanDocument(pasted).basics;
  expect([name, summary]).toEqual(["Dana Whitlock", "Certified équipe, two-way radio"]);
});
