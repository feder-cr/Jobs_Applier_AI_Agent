import { ApiError } from "../../contract/errors";
import type { JobDetail } from "../../contract/schema";
import { inTurn } from "../in-turn";
import { readJob } from "../jobs";
import type { Person } from "../keys";
import { cleanLine } from "../text";
import { resumeText } from "./resume-text";
import { saveScores } from "./scores";
import { nothingUsable, type Work } from "./work";

const LONGEST_DESCRIPTION = 6000;
const LONGEST_REASON = 400; // the contract's

export const scoring: Work<"score_jobs"> = {
  async input(person, { listingIds }) {
    const [resume, jobs] = await Promise.all([resumeOf(person), openJobs(person, listingIds)]);
    return { resume, jobs: jobs.map((job) => ({ listingId: job.listingId, ...jobForAi(job) })) };
  },
  async save(person, { listingIds }, { scores }) {
    const asked = scores.filter(({ listingId }) => listingIds.includes(listingId));
    if (asked.length === 0) throw nothingUsable();
    await saveScores(
      person,
      asked.map(({ listingId, value, reason }) => ({
        listingId,
        score: { value, reason: shortened(cleanLine(reason), LONGEST_REASON) },
      })),
    );
  },
};

/** What a job says about itself, without what other calls know about it. */
export const jobForAi = ({ title, company, locations, workplace, employment, salary, description }: JobDetail) => ({
  title,
  company,
  locations: locations.slice(0, 10),
  workplace,
  employment,
  salary,
  description: shortened(description ?? "", LONGEST_DESCRIPTION),
});

export async function resumeOf(person: Person): Promise<string> {
  const { text } = await resumeText(person);
  if (text) return text;
  throw new ApiError(422, "resume_no_text", "Your resume has no text that can be read. Upload one that has.");
}

/** Without those that closed in the meantime. */
async function openJobs(person: Person, listingIds: string[]): Promise<JobDetail[]> {
  const jobs: JobDetail[] = [];
  for (const read of await inTurn(listingIds, 5, (listingId) => readJob(person, listingId))) {
    if (read.status === "fulfilled") jobs.push(read.value);
    else if (!(read.reason instanceof ApiError && read.reason.code === "job_not_found")) throw read.reason;
  }
  if (jobs.length === 0) throw new ApiError(404, "job_not_found", "These jobs are not open any more.");
  return jobs;
}

const shortened = (text: string, most: number) =>
  text.length > most ? `${text.slice(0, most - 3).trimEnd()}...` : text;
