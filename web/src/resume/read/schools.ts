// Schools and skills. Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { type Dates, dates, year } from "./dates";
import { splitPlace } from "./places";
import { BULLET } from "./work";

export interface School {
  institution: string;
  studyType?: string;
  area?: string;
  startDate?: string;
  endDate?: string;
  score?: string;
}

export const SCHOOL = /universi|college|school|institut|academy|polytechnic|école|hochschule/i;
const DEGREE =
  /^(b\.?sc?|b\.?a|m\.?sc?|m\.?a|mba|ph\.?d|bachelor|master|associate|diploma?|diplom|certificate|bs|ms|ba|ma|beng|meng|high school)\b/i;
const SEPARATOR = /\s*[,•|;·]\s*/;
const HONOURS =
  /^\(?(hons?\.?|honou?rs|first class|upper second|lower second|distinction|merit|(summa |magna )?cum laude)\)?$/i;
const GRADE = "(?:grade|(?:cumulative )?gpa|(?:abschluss)?note|average)\\s*[:-]?\\s*";
/** "Grade: 3.7 / 4.0" on a line of its own, "GPA 3.9" anywhere in one. */
const SCORE = new RegExp(
  `^${GRADE}(\\S.*)$|[,|(•]\\s*${GRADE}(\\d[\\d.,]*(?:\\s*(?:/|of|von)\\s*\\d[\\d.,]*)?%?)\\)?`,
  "i",
);

/** "Bachelor of Science in Nursing", "BSc · Computer Science", "MBA". */
export const degreeOf = (raw: string): Pick<School, "studyType" | "area"> => {
  const [first = "", ...more] = raw.split(/\s*[·,|]\s*|\s+[—–]\s+/).filter((part) => part && !HONOURS.test(part));
  if (more.length && !/\s+in\s+/i.test(first)) return { studyType: first.trim(), area: more.join(", ").trim() };
  const text = raw.replace(/\s*[·,|]\s*/g, " ").trim();
  const [kind = "", field] = text.split(/\s+in\s+/i);
  if (field) return { studyType: kind.trim(), area: field.trim() };
  const short =
    /^(b\.?sc?\.?|m\.?sc?\.?|b\.?a\.?|m\.?a\.?|mba|ph\.?d\.?|beng|meng|bs|ms|diplom)\s+(?:of\s+)?(.+)$/i.exec(text);
  if (short) return { studyType: short[1], area: short[2] };
  return DEGREE.test(text) ? { studyType: text } : { area: text };
};

const isDegree = (line: string | undefined): line is string =>
  line !== undefined && DEGREE.test(line) && !SCHOOL.test(line);

const when = (line: string | undefined): Dates | undefined => (line ? (dates(line) ?? year(line)) : undefined);

/** Each line that names a school, with its dates and its degree beside it, under it, or over it. */
export const educationOf = (listed: string[]): School[] => {
  const scores = new Map<number, string>();
  const lines: string[] = [];
  for (const entry of listed) {
    // A list's mark is not the degree's.
    const line = entry.replace(BULLET, "");
    const score = SCORE.exec(line);
    // Dates beside it are the school's.
    const alone = score?.[1] && !dates(score[1]) ? score[1] : undefined;
    const found = alone ?? score?.[2];
    if (found) scores.set(lines.length - (alone ? 1 : 0), found.trim());
    const rest = score && found ? line.replace(score[0], " ").trim() : line;
    // Dates in a margin come after what they date.
    const after = dates(rest)?.before === "" ? dates(rest)?.after : undefined;
    if (after && rest.endsWith(after)) lines.push(`${after} ${rest.slice(0, -after.length).replace(/[\s|]+$/, "")}`);
    else if (rest) lines.push(rest);
  }
  const degreeFirst = isDegree(lines[0]);
  const at = lines.flatMap((line, i) => {
    // A school without "University" in its name: a line with dates and more, over a degree.
    const dated = when(line);
    const unnamed = dated && (dated.before || dated.after) && !isDegree(line) && DEGREE.test(lines[i + 1] ?? "");
    return SCHOOL.test(line) || unnamed ? [i] : [];
  });
  return at.map((i, index) => {
    const line = lines[i] ?? "";
    const range = dates(line);
    const single = range ? undefined : year(line);
    const written = range ? [range.before, range.after].filter(Boolean).join(", ") : (single?.before ?? line);
    // "BA Business Administration at University of St. Gallen".
    const [, taught = "", there = ""] = /^(.+?)\s+at\s+(.+)$/.exec(written) ?? [];
    const beside = SCHOOL.test(there) && !SCHOOL.test(taught);
    // Where it is, is not what they studied: "Example University | Austin, TX".
    const text = splitPlace(beside ? there : written, /$^/)?.name ?? (beside ? there : written);
    // "TX" is a state; "BA" and "MS" are degrees.
    const parts = text.split(SEPARATOR).filter((part) => part && (!/^[A-Z]{2}$/.test(part) || DEGREE.test(part)));
    // "High School Diploma, Example High School".
    const institution =
      parts.find((part) => SCHOOL.test(part) && !DEGREE.test(part)) ?? parts.find((part) => SCHOOL.test(part)) ?? text;
    const [previous, next, after] = [lines[i - 1], lines[i + 1], lines[i + 2]];
    const above = degreeFirst && isDegree(previous) ? previous : undefined;
    const aboveWhen = when(above);
    // The line under it, unless in a list with degrees first it heads the next school.
    const own = !above && !(degreeFirst && after !== undefined && SCHOOL.test(after));
    const below = own && isDegree(next) ? when(next) : undefined;
    const plain =
      own && next && !SCHOOL.test(next) && !dates(next) && year(next)?.before !== "" && next.length <= 80
        ? next
        : undefined;
    const degree =
      (beside && DEGREE.test(taught) && taught) ||
      single?.after ||
      parts.find((part) => part !== institution) ||
      aboveWhen?.before ||
      above ||
      below?.before ||
      plain;
    // Or a line of dates alone, not past the next school.
    const alone = (SCHOOL.test(next ?? "") ? [] : [next, after])
      .map((l) => (l && !SCHOOL.test(l) ? dates(l) : undefined))
      .find((found) => found && !found.before && !found.after);
    const found = range ?? single ?? aboveWhen ?? below ?? alone;
    const until = at[index + 1] ?? lines.length;
    const score = [...scores].find(([scored]) => scored >= (above ? i - 1 : i) && scored < until)?.[1];
    return {
      institution,
      ...(degree ? degreeOf(degree) : {}),
      startDate: found?.startDate,
      endDate: found?.endDate,
      score,
    };
  });
};

/** A list that a narrow column wrapped, put back: "Quarterly business" / "reviews", "Account" / "management:". */
const rewrapped = (lines: string[]): string[] => {
  const out: string[] = [];
  for (const line of lines) {
    const last = out.at(-1);
    const lastItem = last?.split(SEPARATOR).at(-1)?.trim() ?? "";
    const goesOn =
      last !== undefined &&
      (/[,•|;·]$/.test(last) ||
        (last.endsWith(":") && SEPARATOR.test(line)) ||
        (/^\p{Ll}\S*$/u.test(line) && SEPARATOR.test(last) && lastItem.includes(" ")) ||
        (/^\p{Ll}[^:]*:$/u.test(line) &&
          line.length <= 25 &&
          last.length <= 25 &&
          !SEPARATOR.test(last) &&
          !last.includes(":")));
    if (goesOn) out[out.length - 1] = `${last} ${line}`;
    else out.push(line);
  }
  return out;
};

export interface Skill {
  name: string;
  keywords?: string[];
}

/** "Group: a, b", "Group a · b · c", a group's name over its list, or a plain list. */
export const skillsOf = (written: string[]): Skill[] => {
  // No resume has more. A list that never ends would be joined to one line that grows with every step.
  const lines = rewrapped(written.slice(0, 200));
  const out: Skill[] = [];
  const listed = (line: string) =>
    line
      .split(SEPARATOR)
      .map((item) => item.replace(BULLET, "").trim())
      .filter((item) => item && item.length <= 60);
  // Some layouts put a group's name before every list and no colon after it.
  const lists = lines.filter((line) => SEPARATOR.test(line) && !line.includes(":"));
  const headed = lists.length > 1 && lists.every((line) => (listed(line)[0] ?? "").includes(" "));
  let pending: string | undefined;
  lines.forEach((line, i) => {
    const [, group, list = ""] = /^([^:]{2,40}):\s*(.+)$/.exec(line) ?? [];
    const parts = listed(line);
    if (group) out.push({ name: group.replace(BULLET, "").trim(), keywords: listed(list) });
    else if (!SEPARATOR.test(line)) {
      const next = lines[i + 1];
      const item = line.replace(BULLET, "").trim();
      if (next && SEPARATOR.test(next) && line.length <= 40) pending = item;
      else if (pending) out.push({ name: pending, keywords: [item] });
      else out.push({ name: item });
    } else if (pending) {
      out.push({ name: pending, keywords: parts });
      pending = undefined;
    } else if (headed) {
      const [name = "", ...rest] = (parts[0] ?? "").split(" ");
      out.push({ name, keywords: [rest.join(" "), ...parts.slice(1)] });
    } else for (const name of parts) out.push({ name });
  });
  return out;
};
