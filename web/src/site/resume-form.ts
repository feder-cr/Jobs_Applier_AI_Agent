// The resume form apart from how it looks: its sections, and what a press or a key does to the document.
import type { ResumeChange, ResumeDocument } from "@/contract/schema";
import { period, texts } from "@/resume/document";
import { NETWORKS } from "@/resume/read/basics";
import { MARKER } from "@/resume/read/lines";

/** The document, and the paths in it that follow their text when an entry moves: "work.0.position". */
export interface Editing {
  document: ResumeDocument;
  /** Guesses the person has not checked. */
  unsure: string[];
  /** Entries that are unfolded: "work.0". */
  open: string[];
}

export type ListName = Exclude<keyof ResumeDocument, "basics">;
type Entry<L extends ListName = ListName> = ResumeDocument[L][number];

export interface Line {
  name: string;
  label: string;
  /** Kept as an empty text and never as null. */
  required?: true;
  kind?: "month" | "long";
  hint?: string;
  max?: number;
  /** A month that may still be to come: "Present" is an answer. */
  goesOn?: true;
}

export interface Section<L extends ListName = ListName> {
  list: L;
  title: string;
  /** For the button: "Add a job". */
  add: string;
  max: number;
  blank: Entry<L>;
  lines: Line[];
  /** An entry in two short lines, for when it is folded. */
  says: (entry: Entry<L>) => [string, string];
}

const joined = (...parts: (string | null)[]) => parts.filter(Boolean).join(", ");
const section = <L extends ListName>(made: Section<L>) => made as unknown as Section;
const START: Line = { name: "startDate", label: "From", kind: "month" };
const END: Line = { name: "endDate", label: "To", kind: "month", hint: "Empty if it goes on.", goesOn: true };

export const SECTIONS: Section[] = [
  section({
    list: "work",
    title: "Experience",
    add: "Add a job",
    max: 30,
    blank: { name: "", position: "", location: null, startDate: null, endDate: null, highlights: [""] },
    lines: [
      { name: "position", label: "Job title", required: true },
      { name: "name", label: "Company", required: true },
      START,
      END,
      { name: "location", label: "Place" },
    ],
    says: (job) => [job.position, joined(job.name, period(job.startDate, job.endDate, "en"))],
  }),
  section({
    list: "education",
    title: "Education",
    add: "Add a school",
    max: 15,
    blank: { institution: "", studyType: null, area: null, startDate: null, endDate: null, score: null },
    lines: [
      { name: "institution", label: "School", required: true },
      { name: "studyType", label: "Degree" },
      { name: "area", label: "Subject" },
      { name: "score", label: "Grade" },
      START,
      END,
    ],
    says: (school) => [
      [school.studyType, school.area].filter(Boolean).join(" ") || school.institution,
      joined(
        school.studyType || school.area ? school.institution : null,
        period(school.startDate, school.endDate, "en"),
      ),
    ],
  }),
  section({
    list: "skills",
    title: "Skills",
    add: "Add a group of skills",
    max: 20,
    blank: { name: "", keywords: [] },
    lines: [{ name: "name", label: "Group", required: true, hint: "Like Languages or Tools. It may stay empty." }],
    says: (group) => [group.name || group.keywords.join(", "), group.name ? group.keywords.join(", ") : ""],
  }),
  section({
    list: "projects",
    title: "Projects",
    add: "Add a project",
    max: 20,
    blank: { name: "", url: null, date: null, description: null },
    lines: [
      { name: "name", label: "Name", required: true },
      { name: "date", label: "Date", kind: "month" },
      { name: "url", label: "Link" },
      { name: "description", label: "What it is", kind: "long", max: 1000 },
    ],
    says: (project) => [project.name, joined(project.description)],
  }),
  section({
    list: "certificates",
    title: "Certificates",
    add: "Add a certificate",
    max: 20,
    blank: { name: "", issuer: null, date: null },
    lines: [
      { name: "name", label: "Name", required: true },
      { name: "issuer", label: "From whom" },
      { name: "date", label: "Date", kind: "month" },
    ],
    says: (certificate) => [certificate.name, joined(certificate.issuer, period(null, certificate.date, "en"))],
  }),
  section({
    list: "languages",
    title: "Languages",
    add: "Add a language",
    max: 20,
    blank: { language: "", fluency: null },
    lines: [
      { name: "language", label: "Language", required: true },
      { name: "fluency", label: "How well" },
    ],
    says: (spoken) => [spoken.language, spoken.fluency ?? ""],
  }),
];

/** The most the contract takes of each list inside an entry or in the contact details. */
export const MOST_POINTS = 20;
export const MOST_IN_POINT = 1000;
export const MOST_LINKS = 6;

// ---------------------------------------------------------------- changing it

export const valueAt = (document: ResumeDocument, path: string): unknown =>
  path.split(".").reduce<unknown>((value, key) => (value as Record<string, unknown> | undefined)?.[key], document);

const put = (value: unknown, [key, ...rest]: string[], made: unknown): unknown => {
  if (key === undefined) return made;
  if (Array.isArray(value)) return value.map((one, at) => (String(at) === key ? put(one, rest, made) : one));
  const had = value as Record<string, unknown>;
  return { ...had, [key]: put(had[key], rest, made) };
};

export const withValue = (document: ResumeDocument, path: string, value: unknown): ResumeDocument =>
  put(document, path.split("."), value) as ResumeDocument;

/** Something written. What the person wrote themselves is no longer a guess. */
export const written = (editing: Editing, path: string, value: unknown): Editing => ({
  ...editing,
  document: withValue(editing.document, path, value),
  unsure: checked(editing.unsure, path),
});

export const checked = (unsure: string[], path: string) =>
  unsure.filter((one) => one !== path && !one.startsWith(`${path}.`));

/** A list with its entries in another order, or fewer of them: `sources` are the places they had. */
const arranged = (editing: Editing, path: string, sources: number[]): Editing => {
  const list = valueAt(editing.document, path) as unknown[];
  const follow = (paths: string[]) =>
    paths.flatMap((one) => {
      if (!one.startsWith(`${path}.`)) return [one];
      const [at = "", ...rest] = one.slice(path.length + 1).split(".");
      const now = sources.indexOf(Number(at));
      return now < 0 ? [] : [[path, now, ...rest].join(".")];
    });
  return {
    document: withValue(
      editing.document,
      path,
      sources.map((source) => list[source]),
    ),
    unsure: follow(editing.unsure),
    open: follow(editing.open),
  };
};

const places = (editing: Editing, path: string) => [...(valueAt(editing.document, path) as unknown[]).keys()];

/** One step up (-1) or down (1). At the end of the list nothing happens. */
export const moved = (editing: Editing, path: string, at: number, step: 1 | -1): Editing => {
  const sources = places(editing, path);
  const [from, to] = [sources[at], sources[at + step]];
  if (from === undefined || to === undefined) return editing;
  return arranged(editing, path, sources.with(at, to).with(at + step, from));
};

export const removed = (editing: Editing, path: string, at: number): Editing =>
  arranged(
    editing,
    path,
    places(editing, path).filter((source) => source !== at),
  );

export const added = (editing: Editing, path: string, entry: unknown): Editing => {
  const list = valueAt(editing.document, path) as unknown[];
  return {
    ...editing,
    document: withValue(editing.document, path, [...list, entry]),
    open: [...editing.open, `${path}.${list.length}`],
  };
};

/** What is kept and printed: without points that were begun and stayed empty, and entries that say nothing. */
export const tidied = (editing: Editing): Editing => {
  let tidy = editing;
  for (const { list } of SECTIONS) {
    const full = tidy.document[list].flatMap((entry, at) => (texts(entry).length > 0 ? [at] : []));
    if (full.length < tidy.document[list].length) tidy = arranged(tidy, list, full);
  }
  const { document } = tidy;
  const work = document.work.map((job) => ({ ...job, highlights: job.highlights.filter((point) => point.trim()) }));
  const profiles = document.basics.profiles.filter(({ url }) => url.trim());
  return { ...tidy, document: { ...document, work, basics: { ...document.basics, profiles } } };
};

/** A point as it is typed, or several as they come out of a paste: one a line, without their marks. */
export const pointsIn = (text: string): string[] => {
  if (!text.includes("\n")) return [text];
  const points = text
    .split("\n")
    .map((line) => line.trim().replace(/^\S(?=\s)/u, (mark) => (MARKER.test(mark) ? "" : mark)))
    .map((line) => line.trim())
    .filter(Boolean);
  return points.length > 0 ? points : [""];
};

/**
 * Lines pasted into a point, in place of what was marked there. Only as many as a job still takes, so that no point
 * that was there goes: `left` says how many did not fit.
 */
export const pastedAt = (points: string[], at: number, [start, end]: [number, number], text: string) => {
  const value = points[at] ?? "";
  const lines = pointsIn(text);
  const kept = lines.slice(0, MOST_POINTS - points.length + 1);
  kept[0] = value.slice(0, start) + kept[0];
  kept.push(kept.pop() + value.slice(end));
  return {
    points: points.toSpliced(at, 1, ...kept.map((line) => line.slice(0, MOST_IN_POINT))),
    last: at + kept.length - 1,
    left: lines.length - kept.length,
  };
};

/** "Go, PostgreSQL (since 9.6, on call), Kafka": a comma inside brackets belongs to the skill. */
export const skillsIn = (text: string): string[] =>
  text
    .split(/[,;\n](?![^()]*\))/)
    .map((skill) => skill.trim().slice(0, 400))
    .filter(Boolean)
    .slice(0, 60);

export const linkOf = (url: string): ResumeDocument["basics"]["profiles"][number] => ({
  network: NETWORKS.find(([, host]) => host.test(url))?.[0] ?? "",
  url,
});

// ---------------------------------------------------------------- pointing at it

const BASICS: Record<string, string> = { summary: "Summary", label: "Headline" };

/** Where a path leads, in words: "Experience, Backend Engineer at Marlin Freight". */
export const placeWords = (document: ResumeDocument, path: string): string => {
  const [list, at] = path.split(".");
  if (list === "basics") return BASICS[at ?? ""] ?? "Contact";
  const found = SECTIONS.find((one) => one.list === list);
  if (!found) return "";
  const entry = at === undefined ? undefined : document[found.list][Number(at)];
  if (!entry) return found.title;
  const [name] = found.says(entry);
  const company = "position" in entry && entry.position && entry.name ? ` at ${entry.name}` : "";
  return joined(found.title, name + company);
};

/** Where the characters are that the fonts do not have. */
export const placesOf = (document: ResumeDocument, characters: string[]): string[] =>
  texts(document)
    .filter(([, text]) => characters.some((character) => text.includes(character)))
    .map(([path]) => path);

/** What kind of change this is, for its first words. */
export const kindOf = ({ path, before, after }: ResumeChange): "words" | "new" | "left out" | "order" => {
  if (after === null) return "left out";
  if (before === null) return "new";
  return /^(work|skills|projects|education|certificates|languages)(\.\d+\.highlights)?$/.test(path) ? "order" : "words";
};
