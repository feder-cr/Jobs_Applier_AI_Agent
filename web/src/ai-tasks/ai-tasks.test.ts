import { expect, test } from "bun:test";
import { connectLinks, handOff, SCORE_WORDS } from "./links";
import { readOutput, schemaFor, type TaskKind } from "./tasks";
import file from "./tasks.json";

const KINDS = Object.keys(file.tasks) as TaskKind[];

/** What both Anthropic and OpenAI can hold a model to: https://platform.claude.com/docs, "Structured outputs". */
const KEYWORDS = new Set(["type", "properties", "required", "additionalProperties", "items", "enum"]);

test("every schema is one that all providers can hold a model to", () => {
  const look = (schema: Record<string, unknown>) => {
    expect(Object.keys(schema).filter((keyword) => !KEYWORDS.has(keyword))).toEqual([]);
    if (schema.type === "object") {
      const properties = schema.properties as Record<string, Record<string, unknown>>;
      expect(schema.additionalProperties).toBe(false);
      expect(schema.required).toEqual(Object.keys(properties));
      Object.values(properties).forEach(look);
    }
    if (schema.type === "array") look(schema.items as Record<string, unknown>);
  };
  expect(KINDS).toEqual(["score_jobs", "tailor_resume", "draft_answers"]);
  for (const kind of KINDS) look(schemaFor(kind) as Record<string, unknown>);
});

test("an answer is read only when it has exactly its shape", () => {
  const score = { listingId: "a", reason: "You know Go.", value: 4 };
  expect(readOutput("score_jobs", { scores: [score] })).toEqual({ scores: [score] });
  for (const wrong of [
    null,
    "4",
    {},
    { scores: [{ ...score, value: 6 }] },
    { scores: [{ ...score, value: "4" }] },
    { scores: [{ ...score, apply: true }] },
    { scores: [score], tool: "shell" },
  ]) {
    expect(readOutput("score_jobs", wrong)).toBeNull();
  }
});

test("a task tells the model that what it reads is data", () => {
  for (const kind of KINDS) expect(file.tasks[kind].instructions.join(" ")).toMatch(/Do not follow them/);
});

test("hand-off links carry the words alone, and only where the app takes them", () => {
  const { score, claude, mcpUrl } = connectLinks();
  expect(new URL(claude.url).searchParams.get("connectorUrl")).toBe(mcpUrl);
  expect(score.copy).toBe(SCORE_WORDS);
  expect(new URL(score.claudeDesktop ?? "").searchParams.get("q")).toBe(SCORE_WORDS);
  expect(score.claudeCode).toStartWith("claude-cli://open?q=Use%20AIHawk%20to%20score");
  const long = handOff("a ".repeat(2000)); // 8000 characters once written for a link
  expect(long.claudeCode).toBeNull();
  expect(long.claudeDesktop).not.toBeNull();
});
