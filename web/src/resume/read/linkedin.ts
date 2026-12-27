// LinkedIn's "Save to PDF". Its text comes sidebar first (Contact, Top Skills, Languages, Certifications), then the main
// column: name, headline, place, Summary, Experience, Education. Every role has its title over its dates, and a company
// with several roles heads them with its total time.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { basicsOf, looksLikeName } from "./basics";
import { dates, year } from "./dates";
import type { Certificate } from "./extras";
import { degreeOf, SCHOOL, type School } from "./schools";
import { BULLET, type Job } from "./work";

const SIDEBAR = /^(Contact|Top Skills|Languages|Certifications|Honors-Awards|Publications|Patents)$/;
const MAIN = /^(Summary|Experience|Education)$/;
/** What a contact is, after it: "jane.example.com (Personal)". */
const LABEL = /\s*\((LinkedIn|Personal|Company|Portfolio|Blog|Other|Mobile|Home|Work|RSS Feed)\)$/;
const SPAN = "(?:less than a year|\\d+ years?(?: \\d+ months?)?|\\d+ months?)";
const TOTAL = new RegExp(`^${SPAN}$`);
const ROLE = new RegExp(`^(.+?)\\s*\\(${SPAN}\\)$`);
/** "Berlin, Germany", "Greater Boston Area", "Remote". */
const PLACE = /^(\p{Lu}[\p{L} .'-]*(, \p{Lu}[\p{L} .'-]*){1,3}|\p{Lu}[\p{L} .'-]* Area|Remote|Hybrid)$/u;

/** The dates of "January 2021 - Present (4 years)". */
const roleDates = (line: string | undefined) => {
  const range = ROLE.exec(line ?? "")?.[1];
  const found = range ? dates(range) : undefined;
  return found && !found.before && !found.after ? found : undefined;
};

export const isLinkedInPdf = (lines: string[]): boolean =>
  lines[0] === "Contact" &&
  lines.some((line) => /linkedin\.com\/in\//i.test(line)) &&
  lines.some((line) => MAIN.test(line)) &&
  lines.some((line) => roleDates(line));

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** The name, a few lines over the place: the line most like the profile's address, else the one two lines up. */
const nameIndex = (lines: string[], placeAt: number): number => {
  const link = lines.find((line) => /linkedin\.com\/in\//i.test(line)) ?? "";
  const slug = plain(link.split(/linkedin\.com\/in\//i)[1] ?? "").split(/[^a-z]+/);
  const likeness = (line: string) => {
    const words = plain(line)
      .split(/[^a-z]+/)
      .filter((word) => word.length >= 2);
    if (slug.some((part) => part.length >= 4 && part === words.join(""))) return 3;
    return words.filter((word) => slug.includes(word)).length;
  };
  const names = lines
    .map((_, index) => index)
    .filter((index) => index >= Math.max(1, placeAt - 5) && index < placeAt && looksLikeName(lines[index] ?? "", true));
  const best = Math.max(0, ...names.map((index) => likeness(lines[index] ?? "")));
  if (best) return names.find((index) => likeness(lines[index] ?? "") === best) ?? -1;
  return names.findLast((index) => index <= placeAt - 2) ?? names.at(-1) ?? -1;
};

const sidebarOf = (lines: string[]) => {
  const sections = new Map<string, string[]>([["Contact", []]]);
  let list = sections.get("Contact") ?? [];
  let contact = true;
  for (const line of lines) {
    const text = line.replace(LABEL, "");
    if (SIDEBAR.test(line)) {
      list = [];
      sections.set(line, list);
      contact = line === "Contact";
      // A long address wraps: "www.linkedin.com/in/jane-" then "example-1a2b".
    } else if (contact && /[-/_]$/.test(list.at(-1) ?? "")) list.push(`${list.pop()}${text}`);
    else if (text || !contact) list.push(text);
  }
  return sections;
};

/** A role's text: its points, or its prose as one. */
const described = (lines: string[]): string[] => {
  if (!lines.some((line) => BULLET.test(line))) return lines.length ? [lines.join(" ")] : [];
  const points: string[] = [];
  for (const line of lines)
    if (BULLET.test(line) || !points.length) points.push(line.replace(BULLET, ""));
    else points.push(`${points.pop()} ${line}`);
  return points;
};

/** In a group of roles, whether the line over a title is the last role's text or place, and not a new company. */
const goesOn = (above: string) =>
  (/[.:;!]$/.test(above) && !/\b(Inc|Ltd|Co|Corp|Bros|S\.A|N\.V|L\.L\.C)\.$/i.test(above)) ||
  /^\p{Ll}+(\s|$)/u.test(above) ||
  BULLET.test(above) ||
  above.length > 60 ||
  above.split(" ").length >= 5 ||
  PLACE.test(above);

const rolesOf = (lines: string[]): Job[] => {
  let company = "";
  let group = false;
  const heads = lines
    .map((_, index) => index)
    .filter((index) => index > 0 && roleDates(lines[index]))
    .map((role) => {
      const above = lines[role - 2];
      if (role >= 3 && TOTAL.test(above ?? "")) {
        company = lines[role - 3] ?? "";
        group = true;
        return { role, company, from: role - 3 };
      }
      if (above !== undefined && !roleDates(above) && !(group && goesOn(above))) {
        company = above;
        group = false;
        return { role, company, from: role - 2 };
      }
      if (!group) company = "";
      return { role, company, from: role - 1 };
    });
  return heads.map(({ role, company: name, from: _, ...rest }, index) => {
    const after = lines.slice(role + 1, heads[index + 1]?.from ?? lines.length);
    const placed = PLACE.test(after[0] ?? "");
    const { startDate, endDate } = roleDates(lines[role]) ?? {};
    return {
      ...rest,
      name,
      position: lines[role - 1],
      location: placed ? after[0] : undefined,
      startDate,
      endDate,
      highlights: described(placed ? after.slice(1) : after),
    };
  });
};

const schoolsOf = (lines: string[]): School[] => {
  /** "Bachelor of Science - BS, Computer Science · (2013 - 2017)". */
  const DEGREE_LINE = /(^|\s)·\s*\(([^()]*)\)$/;
  const schools: School[] = [];
  let open = false;
  lines.forEach((line, index) => {
    const dated = DEGREE_LINE.exec(line);
    if (!dated && (!open || DEGREE_LINE.test(lines[index + 1] ?? "") || SCHOOL.test(line))) {
      schools.push({ institution: line });
      open = true;
      return;
    }
    const last = schools.at(-1);
    if (!last) return;
    const text = dated ? line.slice(0, dated.index).trim() : line;
    const found = dates(dated?.[2] ?? "") ?? year(dated?.[2] ?? "");
    // The short form goes: "Master of Business Administration - MBA, Finance".
    const degree = text.replace(/\s+-\s+[A-Z][\w.]*(?=,|$)/, "");
    Object.assign(last, degree ? degreeOf(degree) : {}, { startDate: found?.startDate, endDate: found?.endDate });
    open = false;
  });
  return schools;
};

/** The resume in a LinkedIn PDF's lines, or undefined when it is not one. */
export const fromLinkedIn = (all: string[]) => {
  const lines = all.filter((line) => !/^Page \d+ of \d+$/.test(line));
  const main = lines.findIndex((line) => MAIN.test(line));
  const placeAt = PLACE.test(lines[main - 1] ?? "") ? main - 1 : main;
  const nameAt = main < 2 ? -1 : nameIndex(lines, placeAt);
  if (nameAt < 0) return undefined;
  const side = sidebarOf(lines.slice(1, nameAt));
  const contact = side.get("Contact") ?? [];
  const sections = new Map<string, string[]>();
  let at = "";
  for (const line of lines.slice(main))
    if (MAIN.test(line)) {
      at = line;
      sections.set(at, sections.get(at) ?? []);
    } else sections.get(at)?.push(line);
  return {
    basics: {
      ...basicsOf(contact, contact.join("\n")),
      name: lines[nameAt],
      label: lines.slice(nameAt + 1, placeAt).join(" ") || undefined,
      place: placeAt < main ? lines[placeAt] : undefined,
      summary: sections.get("Summary")?.join(" ") || undefined,
    },
    work: rolesOf(sections.get("Experience") ?? []),
    education: schoolsOf(sections.get("Education") ?? []),
    skills: (side.get("Top Skills") ?? []).map((name) => ({ name })),
    languages: (side.get("Languages") ?? []).map((line) => {
      const [, language = line, fluency] = /^(.+?)\s*\((.+)\)$/.exec(line) ?? [];
      return { language, fluency };
    }),
    certificates: (side.get("Certifications") ?? []).map((name): Certificate => ({ name })),
    projects: [],
  };
};
