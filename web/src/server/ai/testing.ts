// For tests: the four AI providers in memory. They answer in their own shapes to requests in their own shapes.
import { afterEach, beforeEach, spyOn } from "bun:test";
import type { AiKeyProvider } from "../../contract/schema";
import { idle } from "../later";

const HOSTS: Record<string, AiKeyProvider> = {
  "api.anthropic.com": "anthropic",
  "api.openai.com": "openai",
  "openrouter.ai": "openrouter",
  "api.orcarouter.ai": "orcarouter",
};

export interface Asked {
  provider: AiKeyProvider;
  path: string;
  key: string;
  // biome-ignore lint/suspicious/noExplicitAny: each provider has a shape of its own, and tests look into all of them.
  body: any;
  /** What the person gave and what strangers wrote, read back from the message. */
  // biome-ignore lint/suspicious/noExplicitAny: it depends on the task.
  input: any;
}
type Reply = object | Response | Error | ((asked: Asked) => object | Promise<object>);

export const KEYS: Record<AiKeyProvider, string> = {
  anthropic: "sk-ant-api03-invented-key-AAAA",
  openai: "sk-proj-invented-key-BBBB",
  openrouter: "sk-or-v1-invented-key-CCCC",
  orcarouter: "sk-orca-invented-key-DDDD",
};

/** Call it once in a test file. What is in `replies` is given to the next questions in turn. */
export function fakeAi() {
  const fake = {
    asked: [] as Asked[],
    replies: [] as Reply[],
    /** The questions, without the requests that only try a key. */
    questions: () => fake.asked.filter(({ body }) => body !== null),
  };
  const answer = async (address: unknown, init: RequestInit = {}): Promise<Response> => {
    const url = new URL(String(address));
    const provider = HOSTS[url.host];
    if (!provider) throw new Error(`A test reached for ${url.host}.`);
    const headers = new Headers(init.headers);
    const key = headers.get("x-api-key") ?? headers.get("authorization")?.replace("Bearer ", "") ?? "";
    const body = init.body ? JSON.parse(String(init.body)) : null;
    const question = body?.input ?? body?.messages?.findLast(({ role }: { role: string }) => role === "user")?.content;
    const asked = { provider, path: url.pathname, key, body, input: question ? JSON.parse(question) : null };
    fake.asked.push(asked);
    if (url.pathname === "/api/v1/auth/keys") return Response.json({ key: KEYS.openrouter });
    if (key !== KEYS[provider]) return Response.json({ error: { message: "No such key" } }, { status: 401 });
    if (!body) return Response.json({ data: [] });
    const reply = fake.replies.shift();
    if (!reply) throw new Error("A test asked more of an AI than it has replies for.");
    if (reply instanceof Error) throw reply;
    if (reply instanceof Response) return reply;
    return Response.json(wrapped(provider, JSON.stringify(typeof reply === "function" ? await reply(asked) : reply)));
  };
  let spy: ReturnType<typeof spyOn>;
  beforeEach(() => {
    spy = spyOn(globalThis, "fetch").mockImplementation(answer as typeof fetch);
    fake.asked = [];
    fake.replies = [];
  });
  afterEach(async () => {
    await idle();
    spy.mockRestore();
  });
  return fake;
}

function wrapped(provider: AiKeyProvider, text: string): object {
  if (provider === "anthropic") {
    const thinking = { type: "thinking", thinking: "", signature: "x" };
    return { stop_reason: "end_turn", content: [thinking, { type: "text", text }] };
  }
  if (provider === "openai") {
    const message = { type: "message", content: [{ type: "output_text", text }] };
    return { status: "completed", error: null, output: [{ type: "reasoning", summary: [] }, message] };
  }
  return { choices: [{ finish_reason: "stop", message: { role: "assistant", content: text } }] };
}
