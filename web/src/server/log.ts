// One line of JSON for each thing worth knowing. Never a request's body, an email address, a key, a resume or an answer.
import { randomUUID } from "node:crypto";

type Facts = Record<string, string | number | boolean | null | undefined>;

export function log(event: string, facts: Facts = {}): void {
  console.log(JSON.stringify({ at: new Date().toISOString(), event, ...facts }));
}

/** Logs an error nobody expected and returns the id that finds the line again. */
export function logFailure(event: string, error: unknown, facts: Facts = {}): string {
  const id = randomUUID();
  log(event, { id, ...facts, ...about(error) });
  return id;
}

/** Where it broke and its codes, without the message: JSON.parse and Postgres both quote what they were given. */
function about(error: unknown): Facts {
  if (!(error instanceof Error)) return { error: typeof error };
  const details = error as Error & Record<string, unknown>;
  const facts: Facts = { error: error.name };
  for (const name of ["code", "status", "requestId", "table", "column", "constraint"]) {
    const value = details[name];
    if (typeof value === "string" || typeof value === "number") facts[name] = value;
  }
  const cause = (error.cause as { code?: unknown } | undefined)?.code;
  if (typeof cause === "string") facts.cause = cause;
  const frames = error.stack?.split("\n").filter((line) => /^\s+at /.test(line));
  facts.where = frames
    ?.slice(0, 6)
    .map((line) => line.trim())
    .join(" ");
  return facts;
}
