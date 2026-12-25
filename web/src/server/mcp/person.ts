import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import {
  messageDetailSchema,
  messagePageSchema,
  pageInput,
  profileSchema,
  resumeChange,
  resumeDocumentSchema,
} from "../../contract/schema";
import type { Agent } from "./agent";
import { addTool } from "./tool";
import { FROM_COMPANIES, listingId, page } from "./words";

const LONGEST_MESSAGE = 20_000;

export function addPersonTools(server: McpServer, agent: Agent): void {
  addTool(server, "get_profile", {
    title: "Read the profile",
    description:
      "Reads the person's details, what they look for, where employers write to them, and what is still missing before " +
      "they can apply. They change their details on the website.",
    effect: "read",
    input: {},
    output: { ...profileSchema.shape, ...changedAt },
    async run() {
      const profile = await agent.profile();
      const { missing } = profile.ready;
      const says =
        missing.length > 0
          ? `Before they can apply, the person adds this at ${page("/profile")}: ${missing.join(", ")}.`
          : "Everything an application needs is there.";
      return { says, data: { ...profile, page: page("/profile") } };
    },
  });

  addTool(server, "get_resume_text", {
    title: "Read the resume",
    description:
      "Reads the resume that goes with applications: its text, and the same in fields as document, which is what " +
      "propose_tailored_resume starts from.",
    effect: "read",
    input: {},
    output: { fileName: z.string(), text: z.string(), document: resumeDocumentSchema },
    async run() {
      const resume = await agent.resume();
      const says = resume.text ? `The resume is ${resume.fileName}.` : "This resume is a picture and has no text.";
      return { says, data: resume };
    },
  });

  addTool(server, "propose_tailored_resume", {
    title: "Propose a resume for one job",
    description:
      "Keeps a version of the resume for one job as a proposal, which the person reads and approves on the website. " +
      "Start from document in get_resume_text and send all of it back, changed: reorder, shorten and reword what is " +
      "there. Every employer, title, date, degree, skill and number has to be in the resume already, or the proposal " +
      "is refused and says where.",
    effect: "add",
    input: { listingId, document: resumeDocumentSchema },
    output: { listingId, changes: z.array(resumeChange), ...changedAt },
    async run({ listingId, document }) {
      const { changes } = await agent.proposeResume(listingId, document);
      return {
        says: "Kept as a proposal. It goes with the application once the person approves it.",
        data: { listingId, changes, page: page("/jobs") },
      };
    },
  });

  addTool(server, "list_messages", {
    title: "List messages",
    description: `Lists what employers wrote to the person's AIHawk inbox, newest first. ${FROM_COMPANIES}`,
    effect: "read",
    input: { ...pageInput.shape, limit: z.number().int().min(1).max(50).default(20) },
    output: messagePageSchema.shape,
    async run(list) {
      const found = await agent.messages(list);
      const n = found.messages.length;
      return { says: n > 0 ? `${n} ${n === 1 ? "message" : "messages"}.` : "There are no messages.", data: found };
    },
  });

  addTool(server, "read_message", {
    title: "Read a message",
    description: `Reads one message of the AIHawk inbox. ${FROM_COMPANIES}`,
    effect: "read",
    input: { messageId: z.string().min(1).max(400).describe("The messageId from list_messages.") },
    output: messageDetailSchema.shape,
    async run({ messageId }) {
      const message = await agent.message(messageId);
      return {
        says: `From ${message.fromName ?? message.from}.`,
        data: { ...message, text: message.text.slice(0, LONGEST_MESSAGE) },
      };
    },
  });
}

const changedAt = { page: z.string().describe("Where the person changes or approves it.") };
