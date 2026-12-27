// The tools of /mcp, for Claude, ChatGPT and any other app a person let in. One server is made for each request and
// knows nothing of the one before it.
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { WebStandardStreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/webStandardStreamableHttp.js";
import { z } from "zod";
import { ApiError } from "../../contract/errors";
import { readBytes } from "../http";
import { countAgainst } from "../limits";
import { issuer, resourceMetadataUrl, SCOPE } from "../oauth/metadata";
import { findAgent } from "../oauth/tokens";
import { type Agent, agentFor } from "./agent";
import { addApplicationTools } from "./applications";
import { addJobTools } from "./jobs";
import { addPersonTools } from "./person";
import { INSTRUCTIONS } from "./words";

const VERSION = "1.0.0";
const MOST_BYTES = 512 * 1024;

export async function answerAgent(request: Request): Promise<Response> {
  const token = /^Bearer +(\S+)$/i.exec(request.headers.get("authorization") ?? "")?.[1];
  const person = token ? await findAgent(token) : null;
  if (!person) return signedOut(token !== undefined);
  if (request.method !== "POST") {
    // There is no stream to listen to and no session to end: every answer comes with its question.
    return notAnswered(405, -32000, "Send a POST.", { Allow: "POST, OPTIONS" });
  }
  try {
    await countAgainst("person", person.id);
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    return notAnswered(429, -32000, error.message, { "Retry-After": String(error.extra.retryAfterSeconds) });
  }
  let message: unknown;
  try {
    message = JSON.parse(Buffer.from(await readBytes(request, MOST_BYTES)).toString());
  } catch (error) {
    if (error instanceof ApiError) return notAnswered(error.status, -32000, error.message);
    return notAnswered(400, -32700, "This is not JSON.");
  }
  // The protocol dropped lists of messages in 2025-06-18. One would carry many calls past the count above.
  if (Array.isArray(message)) return notAnswered(400, -32600, "Send one message at a time.");
  const server = serverFor(agentFor(person));
  const transport = new WebStandardStreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
  });
  await server.connect(transport);
  try {
    return await transport.handleRequest(request, { parsedBody: message });
  } finally {
    await server.close();
  }
}

/** What makes an app start signing in: where to read who lets it in, and what to ask for. */
function signedOut(hadToken: boolean): Response {
  const challenge = [
    ...(hadToken ? ['error="invalid_token"', 'error_description="This sign-in has ended."'] : []),
    `resource_metadata="${resourceMetadataUrl()}"`,
    `scope="${SCOPE}"`,
  ].join(", ");
  return notAnswered(401, -32001, "Sign in to AIHawk to use its tools.", { "WWW-Authenticate": `Bearer ${challenge}` });
}

const notAnswered = (status: number, code: number, message: string, headers?: Record<string, string>) =>
  Response.json({ jsonrpc: "2.0", id: null, error: { code, message } }, { status, headers });

export function serverFor(agent: Agent): McpServer {
  const server = new McpServer(
    { name: "aihawk", title: "AIHawk", version: VERSION, websiteUrl: issuer() },
    { instructions: INSTRUCTIONS },
  );
  addJobTools(server, agent);
  addPersonTools(server, agent);
  addApplicationTools(server, agent);
  server.registerPrompt(
    "job_search",
    {
      title: "Search for a job",
      description: "Finds jobs that fit the resume, scores them, and prepares the ones the person picks.",
      argsSchema: { lookingFor: z.string().max(500).optional().describe("What to look for, in the person's words.") },
    },
    ({ lookingFor }) => ({
      messages: [{ role: "user", content: { type: "text", text: firstWords(lookingFor) } }],
    }),
  );
  return server;
}

const firstWords = (lookingFor?: string) =>
  `Use AIHawk to help me find a job. ${lookingFor ? `I am looking for this: ${lookingFor}` : "Use the search I saved."}

Read my profile and my resume first, and tell me when something is missing. Then find the newest jobs, score the ones without a score from 1 to 5 against my resume, save the scores, and show me the five best with a line on why each one fits and what is missing. Ask me which ones to prepare. When their forms are filled in, propose answers to the open questions from my resume and details, ask me what they do not say, and give me the page where I read and send each one.`;
