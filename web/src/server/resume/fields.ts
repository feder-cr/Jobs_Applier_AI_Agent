import type { ResumeDocument } from "../../contract/schema";
import { linkTo } from "../../resume/document";
import type { Candidate } from "../tsenta/client";

/** What a built resume says in fields. It goes with the application beside the PDF. */
export type Structured = Pick<Candidate, "workHistory" | "education" | "skills" | "links">;

/** The API takes a month and no year alone. A month nobody named is not made up: the date is left out. */
const monthOf = (date: string | null) => (date && /^\d{4}-\d{2}$/.test(date) ? date : undefined);

/** As the templates print it: a start without an end is "Present". */
const goesOn = (start: string | null, end: string | null) => start !== null && end === null;

/** Whole lines, up to the longest description the API takes. */
function describe(highlights: string[]): string {
  let text = "";
  for (const line of highlights) {
    if (text.length + line.length + 1 > 3000) break;
    text += text ? `\n${line}` : line;
  }
  return text;
}

export function fieldsOf({ work, education, skills, basics }: ResumeDocument): Structured {
  const link = (host: RegExp) =>
    basics.profiles.map(({ url }) => linkTo(url)).find((url) => url && host.test(new URL(url).hostname));
  const linkedin = link(/(^|\.)linkedin\.com$/);
  const github = link(/(^|\.)github\.com$/);
  const website = basics.url && linkTo(basics.url);
  return {
    workHistory: work
      .filter(({ name, position }) => name && position)
      .slice(0, 20)
      .map(({ name, position, location, startDate, endDate, highlights }) => ({
        employer: name,
        title: position,
        ...(location && { location }),
        ...(monthOf(startDate) && { start: monthOf(startDate) }),
        ...(monthOf(endDate) && { end: monthOf(endDate) }),
        ...(goesOn(startDate, endDate) && { end: null }),
        ...(highlights.length > 0 && { description: describe(highlights) }),
      })),
    education: education
      .filter(({ institution, studyType, area }) => institution && (studyType || area))
      .slice(0, 10)
      .map(({ institution, studyType, area, startDate, endDate }) => ({
        school: institution,
        degree: studyType || area || "",
        ...(studyType && area && { field: area }),
        ...(monthOf(startDate) && { start: monthOf(startDate) }),
        ...(monthOf(endDate) && { end: monthOf(endDate) }),
        ...(goesOn(startDate, endDate) && { current: true }),
      })),
    skills: [...new Set(skills.flatMap(({ keywords }) => keywords))]
      .filter((skill) => skill && skill.length <= 100)
      .slice(0, 100),
    links: { ...(linkedin && { linkedin }), ...(github && { github }), ...(website && { website }) },
  };
}
