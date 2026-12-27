// A resume read from its PDF by rules, with no model: text by where it stands on the page, sections by their headings,
// jobs and schools by their dates. It guesses where a name, title or company ends, so those are the person's to check.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { getDocumentProxy } from "unpdf";
import { type ResumeDocument, resumeDocumentSchema } from "@/contract/schema";
import { cleanDocument, cleanText, emptyDocument, texts } from "../document";
import { basicsOf } from "./basics";
import { unspaced, unwrapped } from "./dates";
import { certificatesOf, entries, ITEMS, projectsOf } from "./extras";
import { languagesOf } from "./languages";
import { pageLines } from "./layout";
import { wholeLinks } from "./lines";
import { fromLinkedIn, isLinkedInPdf } from "./linkedin";
import { locationOf } from "./places";
import { educationOf, type Skill, skillsOf } from "./schools";
import { sectionsOf } from "./sections";
import { withoutHeadings, workOf } from "./work";

export interface ReadResume {
  document: ResumeDocument;
  /** Paths of the values a rule guessed. */
  unsure: string[];
}

/** Pictures in front of a line, as Word templates put them. "▪" and "■" are bullets, "©" is text. */
const ICONS = /^(?:\p{Emoji_Presentation}|\p{Extended_Pictographic}\u{FE0F}|\p{Co}|\u{200D}|\u{FE0F}|\s)+(?=\S)/u;
const RULE = /^[-–—_=~*]{3,}$/;
const GUESSED =
  /^(basics\.(name|label|location\.\w+)|work\.\d+\.(position|name|location)|education\.\d+\.(institution|area|studyType))$/;

const partsOf = (lines: string[]) => {
  const linkedIn = isLinkedInPdf(lines) ? fromLinkedIn(lines) : undefined;
  if (linkedIn) return linkedIn;
  const sections = withoutHeadings(sectionsOf(lines));
  // A "Languages" list's Java and Python are skills.
  const spoken = languagesOf(entries(sections.languages).flatMap((line) => line.split(ITEMS)));
  return {
    basics: { ...basicsOf(sections.top, lines.join("\n")), summary: sections.summary.join(" ") || undefined },
    work: workOf(sections.work),
    education: educationOf(sections.education),
    skills: skillsOf(spoken.rest.length ? [...sections.skills, spoken.rest.join(", ")] : sections.skills),
    projects: projectsOf(sections.projects),
    languages: spoken.languages,
    certificates: certificatesOf(sections.certificates),
  };
};

/** Skills with no group of their own share one without a name. */
const grouped = (skills: Skill[]) => {
  const loose = skills.filter(({ keywords }) => !keywords?.length).map(({ name }) => name);
  return [
    ...skills.flatMap(({ name, keywords }) => (keywords?.length ? [{ name, keywords }] : [])),
    ...(loose.length ? [{ name: "", keywords: loose }] : []),
  ];
};

/** What the contract allows and no more: a resume can hold anything, and a field too long would be refused later. */
const fitted = (document: ResumeDocument): ResumeDocument => {
  const line = (text: string) => text.slice(0, 400).trim();
  const short = <T extends object>(item: T): T =>
    Object.fromEntries(
      Object.entries(item).map(([key, value]) => [key, typeof value === "string" ? line(value) : value]),
    ) as T;
  const { basics } = document;
  return resumeDocumentSchema.parse({
    basics: {
      ...short(basics),
      summary: basics.summary?.slice(0, 2000) ?? null,
      location: short(basics.location),
      profiles: basics.profiles.map(short),
    },
    work: document.work.slice(0, 30).map((job) => ({
      ...short(job),
      highlights: job.highlights.slice(0, 20).map((point) => point.slice(0, 1000)),
    })),
    education: document.education.slice(0, 15).map(short),
    skills: document.skills
      .slice(0, 20)
      .map((group) => ({ name: line(group.name), keywords: group.keywords.slice(0, 60).map(line) })),
    projects: document.projects
      .slice(0, 20)
      .map((project) => ({ ...short(project), description: project.description?.slice(0, 1000) ?? null })),
    certificates: document.certificates.slice(0, 20).map(short),
    languages: document.languages.slice(0, 20).map(short),
  });
};

/** The resume in lines of text, top to bottom. */
export const readLines = (raw: string[]): ReadResume => {
  let characters = 0;
  const clean = raw
    .filter((line) => {
      characters += line.length;
      return characters <= MOST_CHARACTERS;
    })
    .map((line) => unspaced(cleanText(line.replace(ICONS, "")).slice(0, 1000)))
    .filter((line) => line && !RULE.test(line));
  const lines = unwrapped(wholeLinks(clean));
  const { basics, work, education, skills, projects, languages, certificates } = partsOf(lines);
  const document = fitted(
    cleanDocument({
      ...emptyDocument(),
      basics: {
        name: basics.name ?? "",
        label: basics.label ?? null,
        email: basics.email ?? null,
        phone: basics.phone ?? null,
        url: basics.url ?? null,
        summary: basics.summary ?? null,
        location: locationOf(basics.place),
        profiles: basics.profiles,
      },
      work: work.map((job) => ({
        name: job.name ?? "",
        position: job.position ?? "",
        location: job.location ?? null,
        startDate: job.startDate ?? null,
        endDate: job.endDate ?? null,
        highlights: job.highlights,
      })),
      education: education.map((school) => ({
        institution: school.institution,
        studyType: school.studyType ?? null,
        area: school.area ?? null,
        startDate: school.startDate ?? null,
        endDate: school.endDate ?? null,
        score: school.score ?? null,
      })),
      skills: grouped(skills),
      projects: projects.map((project) => ({
        name: project.name,
        url: project.url ?? null,
        date: project.date ?? null,
        description: project.description ?? null,
      })),
      languages: languages.map(({ language, fluency }) => ({ language, fluency: fluency ?? null })),
      certificates: certificates.map(({ name, issuer, date }) => ({
        name,
        issuer: issuer ?? null,
        date: date ?? null,
      })),
    }),
  );
  return {
    document,
    unsure: texts(document)
      .map(([path]) => path)
      .filter((path) => GUESSED.test(path)),
  };
};

/** Far more than a resume has. A file made to be slow stops here. */
const MOST_PAGES = 20;
const MOST_PIECES = 20_000;
const MOST_CHARACTERS = 100_000;

/** The resume in a PDF, or null when it has no text that reads as one: a scan, a strange file, somebody's invoice. */
export const readResume = async (pdf: Uint8Array): Promise<ReadResume | null> => {
  try {
    // PDF.js keeps the bytes it is given, so it gets a copy. A Buffer's own slice() is none.
    const file = await getDocumentProxy(new Uint8Array(pdf), { verbosity: 0 });
    const lines: string[] = [];
    let pieces = 0;
    for (let number = 1; number <= Math.min(file.numPages, MOST_PAGES) && pieces < MOST_PIECES; number++) {
      const { items } = await (await file.getPage(number)).getTextContent();
      const placed = items.flatMap((item) =>
        "str" in item
          ? [{ str: item.str, x: item.transform[4], y: item.transform[5], width: item.width, height: item.height }]
          : [],
      );
      pieces += placed.length;
      lines.push(...pageLines(placed.slice(0, MOST_PIECES), number === 1));
    }
    const read = readLines(lines);
    const { basics, work, education } = read.document;
    return basics.name || basics.email || work.length || education.length ? read : null;
  } catch {
    return null;
  }
};
