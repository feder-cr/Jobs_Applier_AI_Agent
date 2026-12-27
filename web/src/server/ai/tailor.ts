// A version of the resume for one job. The AI names lines by their number and gives their new words, and this puts them
// into the person's own resume. So it cannot reach an employer, a title or a date, and what it says too much about a
// line costs that line's new words and not the whole version.
import type { Outputs } from "../../ai-tasks/tasks";
import { ApiError } from "../../contract/errors";
import type { ResumeDocument } from "../../contract/schema";
import { changesBetween } from "../../resume/changes";
import { cleanText } from "../../resume/document";
import { checkTailored } from "../../resume/tailored";
import { readJob } from "../jobs";
import type { Person } from "../keys";
import { resumeApi } from "../resume";
import { jobForAi } from "./score";
import type { Work } from "./work";

export const tailoring: Work<"tailor_resume"> = {
  async input(person, { listingId }) {
    const [resume, job] = await Promise.all([ownResume(person), readJob(person, listingId)]);
    // Said before anything is spent on it. `propose` checks it again.
    if (job.tailoredResume === "approved") {
      throw new ApiError(
        409,
        "already_approved",
        "You approved a resume for this job already. Delete that one first to make another.",
      );
    }
    return { resume: numbered(resume), job: jobForAi(job) };
  },
  async save(person, { listingId }, output) {
    const resume = await ownResume(person);
    const tailored = fitted(resume, output);
    if (changesBetween(resume, tailored).length === 0) {
      throw new ApiError(422, "nothing_to_change", "Your AI would send your resume to this job as it is.");
    }
    await resumeApi(person).propose(listingId, tailored);
  },
};

async function ownResume(person: Person): Promise<ResumeDocument> {
  const { document } = await resumeApi(person).draft();
  if (document.work.length + document.education.length > 0) return document;
  throw new ApiError(409, "no_resume", "There is no resume to start from yet. Add yours first.");
}

/** Without the name and the ways to reach the person, which no AI needs for this. */
function numbered({ basics, work, education, skills, projects, certificates, languages }: ResumeDocument) {
  return {
    headline: basics.label,
    summary: basics.summary,
    work: work.map(({ position, name, startDate, endDate, highlights }, at) => ({
      job: at + 1,
      title: position,
      employer: name,
      from: startDate,
      to: endDate,
      lines: highlights.map((text, line) => ({ line: line + 1, text })),
    })),
    skills: skills.map(({ name, keywords }, at) => ({ group: at + 1, name, keywords })),
    projects: projects.map(({ name, description }, at) => ({ project: at + 1, name, description })),
    education: education.map(({ studyType, area, institution }) => ({ studyType, area, institution })),
    certificates: certificates.map(({ name }) => name),
    languages,
  };
}

/** The resume with what the answer may change in it. Where the answer chose nothing, everything stays. */
export function fitted(resume: ResumeDocument, output: Outputs["tailor_resume"]): ResumeDocument {
  const { basics } = resume;
  const work = resume.work.map((job, at) => {
    const given = output.work.find((one) => one.job === at + 1)?.lines ?? [];
    const lines = chosen(job.highlights, given, ({ line }) => line);
    return lines.length > 0 ? lines : job.highlights.map((own) => ({ own, given: null }));
  });
  const skills = chosen(resume.skills, output.skills, ({ group }) => group).flatMap(({ own, given }) => {
    const wanted = given.keywords.map((keyword) => cleanText(keyword).toLowerCase());
    const keywords = own.keywords
      .filter((keyword) => wanted.includes(keyword.toLowerCase()))
      .sort((a, b) => wanted.indexOf(a.toLowerCase()) - wanted.indexOf(b.toLowerCase()));
    return keywords.length > 0 ? [{ ...own, keywords }] : [];
  });
  const projects = chosen(resume.projects, output.projects, (project) => project).map(({ own }) => own);

  return withoutInvention(
    resume,
    {
      ...resume,
      basics: {
        ...basics,
        label: [basics.label, ...resume.work.map(({ position }) => position)].includes(output.headline)
          ? output.headline
          : basics.label,
        summary: newWords(output.summary, 2000) || basics.summary,
      },
      work: resume.work.map((job, at) => ({
        ...job,
        highlights: (work[at] ?? []).map(({ own, given }) => newWords(given?.text ?? "", 1000) || own),
      })),
      skills: skills.length > 0 ? skills : resume.skills,
      projects: projects.length > 0 ? projects : resume.projects,
    },
    work.map((lines) => lines.map(({ own }) => own)),
  );
}

/** Empty when it is longer than a resume may have it. */
function newWords(text: string, most: number): string {
  const words = cleanText(text);
  return words.length > most ? "" : words;
}

/** The person's own words wherever the new ones say more than the resume does. */
function withoutInvention(resume: ResumeDocument, version: ResumeDocument, ownLines: string[][]): ResumeDocument {
  const wrong = placesWrong(resume, version);
  if (wrong.length === 0) return version;
  const { basics } = version;
  const corrected = {
    ...version,
    basics: { ...basics, summary: wrong.includes("basics.summary") ? resume.basics.summary : basics.summary },
    work: version.work.map((job, at) => ({
      ...job,
      highlights: job.highlights.map((text, line) =>
        wrong.includes(`work.${at}.highlights.${line}`) ? (ownLines[at]?.[line] ?? text) : text,
      ),
    })),
  };
  // An own line that came back can be the one another new line was taken for. Such a job stays as it was.
  const still = placesWrong(resume, corrected);
  return {
    ...corrected,
    work: corrected.work.map((job, at) =>
      still.some((path) => path.startsWith(`work.${at}.`)) ? (resume.work[at] ?? job) : job,
    ),
  };
}

const placesWrong = (resume: ResumeDocument, version: ResumeDocument) =>
  checkTailored(resume, version).map(({ path }) => path);

/** The entries an answer names by their number from 1, in its order. A number that is not there, or comes twice, is passed over. */
function chosen<Own, Given>(
  own: Own[],
  given: Given[],
  numberOf: (one: Given) => number,
): { own: Own; given: Given }[] {
  const seen = new Set<number>();
  return given.flatMap((one) => {
    const number = numberOf(one);
    const entry = own[number - 1];
    if (entry === undefined || seen.has(number)) return [];
    seen.add(number);
    return [{ own: entry, given: one }];
  });
}
