import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import {
  type Job,
  jobDetailSchema,
  jobPageSchema,
  jobSchema,
  jobSearchInput,
  MAX_JOBS_PER_APPLY,
  scoreSchema,
  searchSchema,
} from "../../contract/schema";
import type { Agent } from "./agent";
import { addTool } from "./tool";
import { FROM_COMPANIES, listingId, page } from "./words";

const LONGEST_DESCRIPTION = 20_000;

/** The logo is for the pages of the site: its address opens nothing in someone's AI. */
const withoutLogo = <One extends Job>({ logo: _, ...job }: One) => job;

export function addJobTools(server: McpServer, agent: Agent): void {
  addTool(server, "find_jobs", {
    title: "Find jobs",
    description:
      "Lists open jobs. With no title, place or filter at all it uses the search the person saved. " +
      "Each job says whether they applied already and how well it was scored. To go on in the same list, call it again " +
      `with nextCursor as cursor. ${FROM_COMPANIES}`,
    effect: "read",
    input: {
      ...jobSearchInput.shape,
      limit: z.number().int().min(1).max(50).default(20),
      unscored: z.boolean().optional().describe("Leave out jobs that have a score. A page can then be shorter."),
    },
    output: { ...jobPageSchema.shape, jobs: z.array(jobSchema.omit({ logo: true })) },
    async run({ unscored, ...search }) {
      const found = await agent.searchJobs(search);
      const jobs = unscored ? found.jobs.filter(({ score }) => score === null) : found.jobs;
      const unknown = found.unknownPlaces.length > 0 ? ` No place is called ${found.unknownPlaces.join(" or ")}.` : "";
      const more = found.nextCursor ? " There are more." : "";
      return {
        says: `${count(jobs.length, "job")}.${more}${unknown}`,
        data: { ...found, jobs: jobs.map(withoutLogo) },
      };
    },
  });

  addTool(server, "get_job", {
    title: "Read a job",
    description: `Reads one job with its description. ${FROM_COMPANIES}`,
    effect: "read",
    input: { listingId },
    output: jobDetailSchema.omit({ logo: true }).shape,
    async run(input) {
      const job = await agent.job(input.listingId);
      const description = job.description?.slice(0, LONGEST_DESCRIPTION) ?? null;
      return { says: `${job.title} at ${job.company}.`, data: { ...withoutLogo(job), description } };
    },
  });

  addTool(server, "update_search", {
    title: "Change the saved search",
    description:
      "Changes what the person looks for, which is what find_jobs and the website use by default. Only the fields sent " +
      "change, and a list replaces the one before it. To look for something once, pass it to find_jobs.",
    effect: "change",
    input: searchSchema.partial().shape,
    output: { before: searchSchema, search: searchSchema },
    async run(changes) {
      const { search: before } = await agent.profile();
      return { says: "The search is saved.", data: { before, search: await agent.updateSearch(changes) } };
    },
  });

  addTool(server, "save_job_scores", {
    title: "Save job scores",
    description:
      "Saves how well jobs fit the person's resume, from 1 (no fit) to 5 (asks for what they have done), each with a " +
      "reason of a sentence or two that they see beside the job. A new score replaces the one before it.",
    effect: "add",
    input: {
      scores: z
        .array(z.object({ listingId, score: scoreSchema.shape.value, reason: scoreSchema.shape.reason.min(1) }))
        .min(1)
        .max(50),
    },
    output: { saved: z.number().int() },
    async run({ scores }) {
      const saved = await agent.saveScores(
        scores.map(({ listingId, score, reason }) => ({ listingId, score: { value: score, reason } })),
      );
      return { says: `Saved ${count(saved.saved, "score")}.`, data: saved };
    },
  });

  addTool(server, "prepare_applications", {
    title: "Prepare applications",
    description:
      "Has the employer's form filled in for each of these jobs. Nothing is sent: the person reads each form on the " +
      "website and sends it from there. Call it for jobs the person chose. A job whose form cannot be shown first is " +
      "not started, and the person decides about it on the website.",
    effect: "add",
    input: { listingIds: z.array(listingId).min(1).max(MAX_JOBS_PER_APPLY) },
    output: {
      started: z.array(z.object({ listingId, applicationId: z.string(), readAt: z.string() })),
      notStarted: z.array(
        z.object({ listingId, code: z.string(), message: z.string(), decideAt: z.string().nullable() }),
      ),
      applicationsLeft: z.number().int(),
    },
    async run({ listingIds }) {
      const { results, applicationsLeft } = await agent.prepare(listingIds);
      const started = results.flatMap((result) =>
        result.ok
          ? [
              {
                listingId: result.listingId ?? "",
                applicationId: result.application.applicationId,
                readAt: page(`/applications/${result.application.applicationId}/review`),
              },
            ]
          : [],
      );
      const notStarted = results.flatMap((result) =>
        result.ok
          ? []
          : [
              {
                listingId: result.listingId ?? "",
                code: result.code,
                message: result.message,
                decideAt: result.code === "not_reviewable" ? page("/jobs") : null,
              },
            ],
      );
      const says =
        started.length > 0
          ? `${count(started.length, "form")} being filled in, which takes a few minutes. Nothing is sent until the person reads each one and sends it at ${page("/applications")}.`
          : "Nothing was started. Each job says why.";
      return { says, data: { started, notStarted, applicationsLeft: applicationsLeft.total } };
    },
  });
}

const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
