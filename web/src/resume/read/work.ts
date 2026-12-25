// Jobs from the lines under "Experience": where each starts, and which line is its title, its company and its place.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { TITLE } from "./basics";
import { type Dates, dates, since } from "./dates";
import { splitPlace } from "./places";

export interface Job {
  position?: string;
  name?: string;
  location?: string;
  startDate?: string;
  endDate?: string;
  highlights: string[];
}

/** A list item's mark. */
export const BULLET = /^[•▪◦·*\-–■□●○◆◇►▸▶➢➤✓✔❖]\s*/;
const COMPANY =
  /\b(ltd|inc|llc|gmbh|corp|co\.|company|group|labs|technologies|hospital|bank|university|council|agency|partners|studio|plc|sa|ag)\b/i;
const VERB =
  /^(led|lead|built|managed|developed|created|designed|worked|improved|drove|owned|ran|wrote|shipped|launched|delivered|increased|reduced|cut|grew|advise|supervise|trained|helped|taught|served|handled|prepared|maintained|supported)\b/i;
/** How they worked there, after the company: "Acme Corp · Full-time". */
const KIND =
  /\s*·\s*(full-time|part-time|contract|self-employed|freelance|internship|apprenticeship|seasonal|temporary)$/i;
/** Title Case or capitals, small words aside: "Head of Marketing", "UI/UX Designer", "CTO". */
const TITLE_CASE = /^\p{Lu}\S*( (\p{Lu}\S*|of|and|&|the|for|in|at|to))*$/u;
const NAMES = /^\p{Lu}[\p{L}\d&.'’-]*(\s\p{Lu}[\p{L}\d&.'’-]*)*$/u;

const wordCount = (line: string) => line.split(" ").length;

/** A line that can be a company's name: short, with a capital, no sentence. */
const companyLine = (line: string) =>
  line.length <= 60 &&
  wordCount(line) <= 7 &&
  /^[\p{Lu}\d]/u.test(line) &&
  !/[.;:!?]$/.test(line) &&
  !BULLET.test(line) &&
  !VERB.test(line) &&
  !dates(line);

/** "Engineer, Acme", "Engineer at Acme", "Acme | Engineer": which is which, by its words. */
const titleAndCompany = (text: string): Pick<Job, "position" | "name"> => {
  // A bar says it best: "Registered Nurse, Emergency | Lakeside Hospital".
  const [first, ...rest] = text
    .split(/\s\|\s/.test(text) ? /\s+\|\s+/ : /\s+at\s+|\s*[,@]\s+|\s+[–—-]\s+/i)
    .map((part) => part.trim())
    .filter(Boolean);
  const second = rest.join(", ") || undefined;
  const swapped = first && second && (COMPANY.test(first) || (!TITLE.test(first) && TITLE.test(second)));
  return swapped ? { position: second, name: first } : { position: first, name: second };
};

/** "iOS Developer", "Senior software engineer": a few words that end in a title's word, and no sentence. */
const plainTitle = (line: string) =>
  wordCount(line) <= 4 &&
  /^\S*\p{Lu}/u.test(line) &&
  TITLE.test(line.split(" ").at(-1) ?? "") &&
  !VERB.test(line) &&
  !/\b(the|a|an|with|to|for|and|as|at|in|our|my|on|by|from|into|across)\b/i.test(line);

/** "Title / Company / dates" on three lines: the title two lines up, a company between. */
const stacked = (above: string, line: string) =>
  !BULLET.test(above) &&
  !dates(above) &&
  above.length <= 80 &&
  !/[.;:!?]$/.test(above) &&
  (KIND.test(line) ||
    (TITLE.test(above) &&
      wordCount(above) <= 6 &&
      !TITLE.test(line) &&
      companyLine(line) &&
      // Over "Initech — Austin, TX" it must read as a title: "Lead the engineering team" is a point without its bullet.
      (!(/\s[—–|]\s/.test(line) && splitPlace(line, COMPANY)) || TITLE_CASE.test(above) || plainTitle(above)) &&
      (COMPANY.test(line) || NAMES.test(line) || splitPlace(line, COMPANY) !== undefined)));

/** A company beside dates, under its title. */
const titleAbove = (company: string, title: string) =>
  TITLE_CASE.test(title) &&
  !TITLE.test(company) &&
  !/[|,@]/.test(company) &&
  TITLE.test(title) &&
  wordCount(title) <= 6 &&
  !BULLET.test(title) &&
  !VERB.test(title) &&
  !/[.;:!?]$/.test(title) &&
  !dates(title);

/** A line read as the last job's point that heads the next job: taken back, also from the end of a wrapped point. */
const takeBack = (job: Job | undefined, line: string) => {
  const last = job?.highlights.at(-1);
  if (!job || last === undefined) return;
  if (last === line) job.highlights.pop();
  else if (last.endsWith(` ${line}`)) job.highlights[job.highlights.length - 1] = last.slice(0, -line.length - 1);
};

/** Europass: "01/03/2019 – CURRENT Berlin, Germany" over the role in capitals. */
const europass = (line: string, after: string, previous: string | undefined, next: string | undefined) =>
  /^\d/.test(line) &&
  (previous === undefined || !TITLE.test(previous) || previous === previous.toUpperCase()) &&
  /^\p{Lu}[\p{L} .'-]*, \p{Lu}[\p{L} .'-]*$/u.test(after) &&
  !COMPANY.test(after) &&
  next !== undefined &&
  next === next.toUpperCase() &&
  /\p{Lu}{2}/u.test(next) &&
  !dates(next);

/** The dates on a line that starts a job: a range, or a start alone where a title and a company stand around it. */
const datedAt = (lines: string[], at: number): Dates | undefined => {
  const line = lines[at] ?? "";
  const range = dates(line);
  const start = range ? undefined : since(line);
  if (range || !start) return range;
  if (!start.before && !start.after) return start;
  const [previous, next] = [lines[at - 1], lines[at + 1]];
  // Not a point: "Promoted Mar 2020", "Employee of the Month Jun 2019".
  const company =
    start.before &&
    companyLine(start.before) &&
    !/^\p{L}+ed\b/iu.test(start.before) &&
    !/\bof the\b/i.test(start.before);
  if (company && !start.after && previous !== undefined && titleAbove(start.before, previous)) return start;
  const titled = TITLE.test(start.before || start.after);
  return titled && next !== undefined && companyLine(next) && !TITLE.test(next) ? start : undefined;
};

/** "Alpenstack 2021 – Present" over "Senior Account Manager". */
const companyFirst = (head: string, next: string) =>
  wordCount(next) <= 8 && !/[.;]$/.test(next) && TITLE.test(next.split(" ").at(-1) ?? "") && !TITLE.test(head);

/** Titles that TITLE leaves out: "Founder & CEO", "VP Sales", "Partner". */
const EXECUTIVE = /\b(c[a-z]o|s?vp|evp|partner|principal|chief)\b/i;

/** Written as a title, not a point that ends in a title's word: "Partnered with the product manager". */
const titled = (line: string) =>
  !/^\p{L}+ed\b/iu.test(line) &&
  line
    .split(" ")
    .every((word) => /^[\p{Lu}\d&(]/u.test(word) || /^(of|and|for|the|then|de|du|des|y|e|und)$/.test(word));

/** Dates on a line of their own over "Engineering Manager at Fieldwise". */
const headUnder = (found: Dates, previous: string | undefined, next: string | undefined) => {
  if (found.before || found.after || next === undefined) return undefined;
  if (previous !== undefined && companyLine(previous)) return undefined;
  const [, position = "", name = ""] = /^(.+)\s(?:at|@)\s(.+)$/i.exec(next) ?? [];
  const title = (TITLE.test(position) || EXECUTIVE.test(position)) && titled(position);
  return title && companyLine(`${position} ${name}`) ? { position: position.trim(), name: name.trim() } : undefined;
};

/** Dates in a margin, drawn before the title, with the company under it: "04/2019 – heute | Einkaufsleiter". */
const titleBeside = ({ before, after }: Dates, next: string | undefined) =>
  !before && TITLE.test(after) && !COMPANY.test(after) && next !== undefined && companyLine(next);

/** The line over "Backend Engineer Jan 2019 – Feb 2022" is its company, not the end of the last job's points. */
const companyOver = (line: string, title: string, first: boolean) =>
  !BULLET.test(line) &&
  !VERB.test(line) &&
  !/^\p{L}+ed\b/iu.test(line) &&
  (splitPlace(line, COMPANY) !== undefined ||
    (companyLine(line) && titled(line) && (first || TITLE.test(title) || COMPANY.test(line))));

export const workOf = (lines: string[]): Job[] => {
  const jobs: Job[] = [];
  let bulleted = false;
  let taken = -1;
  const start = (job: Omit<Job, "highlights">, { startDate, endDate }: Dates) => {
    bulleted = false;
    jobs.push({ ...job, startDate, endDate, ...splitPlace(job.name ?? "", COMPANY), highlights: [] });
  };
  lines.forEach((line, i) => {
    if (i === taken) return;
    const found = datedAt(lines, i);
    const [above, previous, next] = [lines[i - 2], lines[i - 1], lines[i + 1]];
    const last = jobs.at(-1);
    if (found) {
      const { before, after } = found;
      if (!before && !after && previous && above && stacked(above, previous)) {
        takeBack(last, above);
        start({ position: above, name: previous.replace(KIND, "") }, found);
      } else if (before && !after && previous && titleAbove(before, previous)) {
        takeBack(last, previous);
        start({ position: previous, name: before }, found);
      } else if (!before && europass(line, after, previous, next)) {
        taken = i + 1;
        start({ ...titleAndCompany(next ?? ""), location: after }, found);
      } else if (titleBeside(found, next)) {
        taken = i + 1;
        start({ position: after, name: next }, found);
      } else {
        const under = headUnder(found, previous, next);
        const head = before || (previous && !BULLET.test(previous) && !datedAt(lines, i - 1) ? previous : "");
        // The company: after the dates, on the next line, or in the title. Not on the next line when that heads the
        // next job, a line of dates under it.
        const below = !after && next !== undefined && companyLine(next) && datedAt(lines, i + 2)?.before !== "";
        const first = below && companyFirst(head, next) && (before || titled(next));
        const named = under ?? (after ? { position: head, name: after } : titleAndCompany(head));
        if (below || under) taken = i + 1;
        if (!under && below) start(first ? { position: next, name: head } : { position: head, name: next }, found);
        else if (!named.name && before && previous && previous !== last?.name && companyOver(previous, before, !last)) {
          takeBack(last, previous);
          start({ ...named, name: previous }, found);
        } else start(named, found);
      }
      return;
    }
    // The line over a line of dates is that job's heading, unless its heading is under it.
    const following = datedAt(lines, i + 1);
    const after = lines[i + 2];
    const heads = following?.before === "" && !headUnder(following, line, after) && !titleBeside(following, after);
    if (!last || (heads && !BULLET.test(line))) return;
    const text = line.replace(BULLET, "");
    const point = last.highlights.length - 1;
    // A point goes on in the next line: in lower case, or without the mark that the job's points have.
    if (!BULLET.test(line) && point >= 0 && (bulleted || /^\p{Ll}/u.test(text)))
      last.highlights[point] = `${last.highlights[point]} ${text}`;
    else last.highlights.push(text);
    bulleted ||= BULLET.test(line);
  });
  return jobs;
};

/** No headings it knows: the jobs start at the first line with a range of dates, or the line over it. */
export const withoutHeadings = <S extends { top: string[]; work: string[]; education: string[] }>(sections: S): S => {
  if (sections.work.length + sections.education.length) return sections;
  const { top } = sections;
  const at = top.findIndex((line) => dates(line));
  const from = at < 0 ? -1 : dates(top[at] ?? "")?.before ? at : at - 1;
  return from < 1 ? sections : { ...sections, top: top.slice(0, from), work: top.slice(from) };
};
