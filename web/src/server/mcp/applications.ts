import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import {
  type Application,
  applicationDetailSchema,
  applicationListInput,
  applicationPageSchema,
  applicationSchema,
  reviewFieldSchema,
  reviewSchema,
} from "../../contract/schema";
import type { Agent } from "./agent";
import { addTool } from "./tool";
import { applicationId, FROM_COMPANIES, page } from "./words";

/** A list of countries says little and fills an agent's memory, unless it is the question that is open. */
const MOST_OPTIONS = 30;

const pageField = { page: z.string().describe("Where the person reads and decides about it.") };
const listed = applicationSchema.extend(pageField);

export function addApplicationTools(server: McpServer, agent: Agent): void {
  addTool(server, "list_applications", {
    title: "List applications",
    description:
      "Lists the person's applications, newest first, with how many wait for them. needs_review: the form is filled in " +
      "and waits to be read. needs_answers: the employer asked something more, which the person answers on its page. " +
      "sending: being filled in or on its way. not_confirmed: sent, and the employer's site did not say that it arrived.",
    effect: "read",
    input: { ...applicationListInput.shape, limit: z.number().int().min(1).max(50).default(20) },
    output: { ...applicationPageSchema.shape, applications: z.array(listed) },
    async run(list) {
      const found = await agent.applications(list);
      const { waiting, sending, sent, failed } = found.counts;
      return {
        says: `${waiting} waiting for the person, ${sending} on their way, ${sent} sent, ${failed} failed.`,
        data: { ...found, applications: found.applications.map(withPage) },
      };
    },
  });

  addTool(server, "get_application", {
    title: "Read an application",
    description:
      "Reads one application: where it stands, what the employer still asks, and the answers it was sent with. " +
      FROM_COMPANIES,
    effect: "read",
    input: { applicationId },
    output: { ...applicationDetailSchema.shape, ...pageField },
    async run(input) {
      const application = await agent.application(input.applicationId);
      return { says: `Its status is ${application.status}.`, data: withPage(application) };
    },
  });

  addTool(server, "read_review", {
    title: "Read a filled form",
    description:
      "Reads the employer's form of an application with the status needs_review, as it is filled in now. needsAnswer " +
      "marks what is still open. A long list of options is left out where the question has an answer already. " +
      FROM_COMPANIES,
    effect: "read",
    input: { applicationId },
    output: { application: listed, fields: z.array(field), expiresAt: reviewSchema.shape.expiresAt },
    async run(input) {
      const { application, fields, expiresAt } = await agent.review(input.applicationId);
      const open = fields.filter(({ needsAnswer }) => needsAnswer).length;
      return {
        says: `${open} of ${fields.length} fields still need an answer. The person sends it at ${withPage(application).page}.`,
        data: {
          application: withPage(application),
          fields: fields.map(({ options, ...rest }) => ({
            ...rest,
            options: rest.needsAnswer || (options?.length ?? 0) <= MOST_OPTIONS ? options : null,
          })),
          expiresAt,
        },
      };
    },
  });

  addTool(server, "draft_answers", {
    title: "Propose answers",
    description:
      "Keeps proposed answers beside the questions of a filled form. The person sees each one with its basis and uses " +
      "it or not, so nothing is answered by this. The basis says where the answer comes from: words of the resume, a " +
      "detail in the profile, or what the person told you. When none of them says it, ask the person. For a question " +
      "with options, the value is that of an option, or several of them where the question takes several.",
    effect: "add",
    input: {
      applicationId,
      drafts: z
        .array(
          z.object({
            fieldId: z.string().min(1).max(640),
            value: z.union([z.string().min(1).max(10_000), z.array(z.string().max(1000)).min(1).max(200)]),
            basis: z.string().min(1).max(1000),
          }),
        )
        .min(1)
        .max(100),
    },
    output: { saved: z.number().int(), ...pageField },
    async run({ applicationId, drafts }) {
      const { saved } = await agent.saveAnswerDrafts(applicationId, drafts);
      const at = page(`/applications/${applicationId}/review`);
      return { says: `Kept as proposals. The person decides about them at ${at}.`, data: { saved, page: at } };
    },
  });
}

const field = reviewFieldSchema.pick({
  fieldId: true,
  section: true,
  label: true,
  kind: true,
  value: true,
  shown: true,
  options: true,
  required: true,
  editable: true,
  needsAnswer: true,
  fileName: true,
  draft: true,
});

function withPage<One extends Application>(application: One): One & { page: string } {
  const { applicationId, status } = application;
  return {
    ...application,
    page: page(`/applications/${applicationId}${status === "needs_review" ? "/review" : ""}`),
  };
}
