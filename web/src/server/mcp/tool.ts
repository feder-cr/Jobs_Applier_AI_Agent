// How a tool answers: a sentence for the agent and the data in fields. Refusals say what happened and what to do.
import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { CallToolResult } from "@modelcontextprotocol/sdk/types.js";
import { z } from "zod";
import { ApiError } from "../../contract/errors";
import { logFailure } from "../log";

/** `read` changes nothing. `add` puts something new beside what is there. `change` replaces what the person had. */
type Effect = "read" | "add" | "change";

interface Tool<Input extends z.ZodRawShape, Output extends z.ZodRawShape> {
  title: string;
  description: string;
  effect: Effect;
  input: Input;
  output: Output;
  run(input: z.output<z.ZodObject<Input>>): Promise<{ says: string; data: z.input<z.ZodObject<Output>> }>;
}

export function addTool<Input extends z.ZodRawShape, Output extends z.ZodRawShape>(
  server: McpServer,
  name: string,
  { title, description, effect, input, output, run }: Tool<Input, Output>,
): void {
  const said = z.object(output);
  const answer = async (given: unknown): Promise<CallToolResult> => {
    try {
      const found = await run(given as z.output<z.ZodObject<Input>>);
      const { says } = found;
      // Only what the tool says it gives: an app that knows the tools refuses an answer with anything more in it.
      const data = said.parse(found.data);
      // Some apps give their model only the text of a result, so the data is there a second time, as the protocol advises.
      const content = [says, JSON.stringify(data)].map((text) => ({ type: "text" as const, text }));
      return { content, structuredContent: data };
    } catch (error) {
      return { isError: true, content: [{ type: "text", text: inWords(name, error) }] };
    }
  };
  server.registerTool(
    name,
    {
      title,
      description,
      inputSchema: input as z.ZodRawShape,
      outputSchema: output as z.ZodRawShape,
      annotations: {
        title,
        readOnlyHint: effect === "read",
        destructiveHint: effect === "change",
        idempotentHint: effect !== "add",
        openWorldHint: false,
      },
    },
    answer,
  );
}

function inWords(tool: string, error: unknown): string {
  if (!(error instanceof ApiError)) {
    logFailure("tool_failed", error, { tool });
    return "AIHawk cannot do this right now. Try again in a minute.";
  }
  const { problems, fields } = error.extra as { problems?: Problem[]; fields?: Record<string, string> };
  const details = [
    ...(problems ?? []).map(({ path, fieldId, message }) => `${path ?? fieldId}: ${message}`),
    ...Object.entries(fields ?? {}).map(([field, message]) => `${field}: ${message}`),
  ];
  return [error.message, ...details.map((line) => `- ${line}`)].join("\n");
}

interface Problem {
  path?: string;
  fieldId?: string;
  message: string;
}
