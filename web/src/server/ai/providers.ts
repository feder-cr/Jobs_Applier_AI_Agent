// The places an AI can be asked with a key the person gave: how each wants to be asked, and what it means by a refusal.
import type { AiKeyProvider } from "../../contract/schema";
import { readBytes } from "../http";
import { logFailure } from "../log";

interface Question {
  name: string;
  instructions: string;
  /** What the person gave and what strangers wrote, as JSON. Never part of the instructions. */
  input: string;
  schema: object;
}
type Effort = "low" | "medium";
interface Provider {
  name: string;
  /** For many jobs at once, and for writing in the person's name. Both can be held to a schema at their provider. */
  models: { quick: string; careful: string };
  url: string;
  headers(key: string): Record<string, string>;
  /** Answers 401 to a key it does not know, and costs nothing. */
  keyCheck: string;
  ask: { path: string; body(model: string, effort: Effort, question: Question): object };
  /** The text of a finished answer, or null when it is cut short, refused or missing. */
  read(answer: unknown): string | null | undefined;
}

const LONGEST_ANSWER = 16_000; // tokens, what a model thinks to itself included
const PATIENCE = 150_000;
const MOST_BYTES = 2 * 1024 * 1024;

const bearer = (key: string) => ({ Authorization: `Bearer ${key}` });

/** What OpenRouter and OrcaRouter both speak. */
const chat = (more: object = {}): Pick<Provider, "ask" | "read"> => ({
  ask: {
    path: "/chat/completions",
    body: (model, _, { name, instructions, input, schema }) => ({
      model,
      messages: [
        { role: "system", content: instructions },
        { role: "user", content: input },
      ],
      max_tokens: LONGEST_ANSWER,
      response_format: { type: "json_schema", json_schema: { name, strict: true, schema } },
      ...more,
    }),
  },
  read(answer) {
    const [choice] =
      (answer as { choices?: { finish_reason?: string; message?: { content?: string } }[] }).choices ?? [];
    return choice?.finish_reason === "stop" ? choice.message?.content : null;
  },
});

const PROVIDERS: Record<AiKeyProvider, Provider> = {
  anthropic: {
    name: "Anthropic",
    models: { quick: "claude-haiku-5-5", careful: "claude-sonnet-5-6" },
    url: "https://api.anthropic.com/v1",
    headers: (key) => ({ "x-api-key": key, "anthropic-version": "2026-10-21" }),
    keyCheck: "/models",
    ask: {
      path: "/messages",
      body: (model, effort, { instructions, input, schema }) => ({
        model,
        max_tokens: LONGEST_ANSWER,
        system: instructions,
        messages: [{ role: "user", content: input }],
        output_config: { effort, format: { type: "json_schema", schema } },
      }),
    },
    read(answer) {
      const { stop_reason, content } = answer as { stop_reason?: string; content?: { type: string; text?: string }[] };
      return stop_reason === "end_turn" ? content?.findLast(({ type }) => type === "text")?.text : null;
    },
  },
  openai: {
    name: "OpenAI",
    models: { quick: "gpt-6-luna", careful: "gpt-6.2-sol" },
    url: "https://api.openai.com/v1",
    headers: bearer,
    keyCheck: "/models",
    ask: {
      path: "/responses",
      body: (model, effort, { name, instructions, input, schema }) => ({
        model,
        store: false,
        instructions,
        input,
        reasoning: { effort },
        max_output_tokens: LONGEST_ANSWER,
        text: { format: { type: "json_schema", name, strict: true, schema } },
      }),
    },
    read(answer) {
      const { status, output } = answer as {
        status?: string;
        output?: { type: string; content?: { type: string; text?: string }[] }[];
      };
      const parts = output?.flatMap(({ type, content }) => (type === "message" ? (content ?? []) : []));
      return status === "completed" ? parts?.find(({ type }) => type === "output_text")?.text : null;
    },
  },
  openrouter: {
    name: "OpenRouter",
    models: { quick: "anthropic/claude-haiku-5.5", careful: "anthropic/claude-sonnet-5.6" },
    url: "https://openrouter.ai/api/v1",
    headers: bearer,
    keyCheck: "/key",
    // Only where the schema is kept, instead of wherever the model is cheapest.
    ...chat({ provider: { require_parameters: true } }),
  },
  orcarouter: {
    name: "OrcaRouter",
    models: { quick: "openai/gpt-6-luna", careful: "openai/gpt-6.2-sol" },
    url: "https://api.orcarouter.ai/v1",
    headers: bearer,
    keyCheck: "/models",
    ...chat(),
  },
};

export const nameOf = (provider: AiKeyProvider): string => PROVIDERS[provider].name;

/** Why there is no answer, in words for the person. */
export class AiTrouble extends Error {
  override name = "AiTrouble";
  constructor(
    message: string,
    /** `key`: only the person can mend it, at the provider. `soon`: asking again in a while may help. */
    readonly kind: "key" | "soon" | "answer",
  ) {
    super(message);
  }
}

/** Throws when the provider does not take this key. */
export async function checkKey(provider: AiKeyProvider, key: string): Promise<void> {
  await call(provider, key, PROVIDERS[provider].keyCheck, 15_000);
}

/** What the AI answered, still unchecked. */
export async function ask(
  provider: AiKeyProvider,
  key: string,
  pace: keyof Provider["models"],
  question: Question,
): Promise<unknown> {
  const { models, ask, read } = PROVIDERS[provider];
  const effort = pace === "quick" ? "low" : "medium";
  const answer = await call(provider, key, ask.path, PATIENCE, ask.body(models[pace], effort, question));
  const text = read(answer);
  try {
    return JSON.parse(text ?? "");
  } catch {
    throw noAnswer();
  }
}

export const noAnswer = () => new AiTrouble("Your AI gave no usable answer. Try again.", "answer");

async function call(
  provider: AiKeyProvider,
  key: string,
  path: string,
  patience: number,
  body?: object,
): Promise<unknown> {
  const { name, url, headers } = PROVIDERS[provider];
  let status: number;
  let answer: unknown;
  try {
    const response = await fetch(url + path, {
      method: body ? "POST" : "GET",
      headers: { ...headers(key), ...(body && { "Content-Type": "application/json" }) },
      body: body && JSON.stringify(body),
      redirect: "error",
      cache: "no-store",
      signal: AbortSignal.timeout(patience),
    });
    status = response.status;
    answer = readJson(Buffer.from(await readBytes(response, MOST_BYTES)).toString());
  } catch (error) {
    // Asking once more would cost them once more, with no reason to think it goes faster.
    if ((error as Error).name === "TimeoutError") throw new AiTrouble(`${name} took too long. Try again.`, "answer");
    logFailure("ai_not_reached", error, { provider });
    throw new AiTrouble(`${name} is not answering right now. Try again in a few minutes.`, "soon");
  }
  const refusal = refusalIn(answer);
  if (status < 300 && !refusal) return answer;
  // OpenRouter answers 200 and then says so when the model failed after it began, some with a status of its own.
  if (status < 300) status = refusal?.status ?? 502;
  throw troubleOf(provider, status, refusal ?? { codes: "", message: "" }, path);
}

function readJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

interface Refusal {
  status: number | null;
  /** The provider's own names for what went wrong. */
  codes: string;
  message: string;
}

function refusalIn(answer: unknown): Refusal | null {
  type Failure = { code?: unknown; type?: unknown; message?: unknown; details?: { error_code?: unknown } };
  const { error, choices } = (answer ?? {}) as { error?: Failure; choices?: { error?: Failure }[] };
  const failure = error ?? choices?.[0]?.error;
  if (!failure) return null;
  const { code, type, message, details } = failure;
  return {
    status: typeof code === "number" ? code : null,
    codes: [code, type, details?.error_code].join(" "),
    message: String(message),
  };
}

function troubleOf(
  provider: AiKeyProvider,
  status: number,
  { codes, message }: Pick<Refusal, "codes" | "message">,
  path: string,
): AiTrouble {
  const { name } = PROVIDERS[provider];
  if (status === 401) return new AiTrouble(`${name} does not take this key. Make a new one there and add it.`, "key");
  // Of a 429 only the codes count: its message can speak of billing when all it means is "slower".
  const atItsLimit =
    /spend|usage_limit|budget|token_quota/.test(codes) || (status === 403 && /\blimit\b|budget|quota/i.test(message));
  if (atItsLimit) {
    return new AiTrouble(`Your ${name} key is at its spending limit. Raise it there, then try again.`, "key");
  }
  if (status === 402 || (status === 429 && /insufficient|credit|billing/.test(codes))) {
    return new AiTrouble(`Your ${name} account has no credit left. Add some there, then try again.`, "key");
  }
  if (status === 403 || status === 404) {
    return new AiTrouble(`Your ${name} key may not use the model this needs. Allow it there, then try again.`, "key");
  }
  if (status === 408 || status === 429 || status >= 500) {
    return new AiTrouble(`${name} is too busy right now. Try again in a few minutes.`, "soon");
  }
  // The message can quote what was sent, so it stays out of the log.
  logFailure("ai_refused", new Error("refused"), { provider, path, status });
  return new AiTrouble(`${name} did not take this. Try again later.`, "answer");
}
