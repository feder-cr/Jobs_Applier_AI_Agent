import { expect, setSystemTime, test } from "bun:test";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";
import { aiKeyProvider, aiTaskInput } from "@/contract/schema";
import { appsIn, PROVIDERS, placeOf, scoreTasks, toScore } from "./ai-work";
import { FakePerson } from "./fake/person";

const job = (listingId: string, rest = {}) => ({ listingId, score: null, application: null, ...rest });

test("one press scores the first twenty jobs that have no score and were not applied to", () => {
  const jobs = [
    job("scored", { score: { value: 4, reason: "Fits." } }),
    job("applied", { application: { applicationId: "app_1", status: "submitted" } }),
    ...Array.from({ length: 30 }, (_, n) => job(`lst_${n}`)),
  ];
  const ids = toScore(jobs);
  expect(ids).toEqual(Array.from({ length: 20 }, (_, n) => `lst_${n}`));
  expect(toScore([])).toEqual([]);
});

test("many jobs are split into tasks the server takes, and none is lost", () => {
  const ids = Array.from({ length: 23 }, (_, n) => `lst_${n}`);
  const tasks = scoreTasks(ids);
  expect(tasks.flatMap((task) => (task.kind === "score_jobs" ? task.listingIds : []))).toEqual(ids);
  for (const task of tasks) expect(aiTaskInput.safeParse(task).success).toBe(true);
  expect(scoreTasks([])).toEqual([]);
});

test("what went wrong is told everywhere but on the page that says it already", () => {
  expect(placeOf({ kind: "score_jobs", listingIds: ["lst_1"] })).toBe("/jobs");
  expect(placeOf({ kind: "draft_answers", applicationId: "app_1" })).toBe("/applications/app_1/review");
  expect(placeOf({ kind: "tailor_resume", listingId: "lst_1" })).toBeNull();
});

test("of the signed in devices, those that are apps go by the name they gave themselves", () => {
  const key = (device: string) => ({ keyId: device, device, createdAt: "", lastUsedAt: null, current: false });
  const names = appsIn(["Claude (MCP)", "Chrome on Linux", "My (own) app (MCP)", "(MCP)"].map(key)).map(
    (one) => one.name,
  );
  expect(names).toEqual(["Claude", "My (own) app"]);
});

test("every provider has a place where its keys are made", () => {
  for (const provider of aiKeyProvider.options) expect(PROVIDERS[provider].keysAt).toStartWith("https://");
});

// The host ends a request after `maxDuration`, and the work of an AI goes on after the answer of the page that asked.
test("every page and route an AI works behind is given the time for it", () => {
  const app = `${import.meta.dir}/../app/`;
  const callers = [...new Bun.Glob("**/*.{ts,tsx}").scanSync(app)].filter((file) =>
    /\buseAiWork\(|\bme\.ai\.(task|start)\(/.test(readFileSync(app + file, "utf8")),
  );
  expect(callers.length).toBeGreaterThan(3);
  for (const file of callers) {
    const at = file.endsWith("route.ts") ? file : `${dirname(file)}/page.tsx`;
    expect([at, readFileSync(app + at, "utf8").includes("export const maxDuration = 300;")]).toEqual([at, true]);
  }
});

const later = (seconds: number) => setSystemTime(Date.now() + seconds * 1000);

test("the invented AI works, runs out of credit, is refused and is slow, by how its key ends", async () => {
  const me = new FakePerson("new.person@example.com");
  const ids = ["lst_001", "lst_002"];
  const asked = { kind: "score_jobs" as const, listingIds: ids };
  await expect(me.ai.start(asked)).rejects.toMatchObject({ code: "no_ai" });
  await expect(me.ai.setKey({ provider: "openai", key: "sk-invented-refused" })).rejects.toMatchObject({
    code: "key_refused",
  });
  expect((await me.ai.status()).active).toBeNull();
  try {
    const run = async (key: string, seconds: number) => {
      const saved = await me.ai.setKey({ provider: "openai", key });
      expect(JSON.stringify(saved)).not.toContain(key);
      const { taskId } = await me.ai.start(asked);
      later(seconds);
      return me.ai.task(taskId);
    };
    expect(await run("sk-invented-empty", 10)).toMatchObject({
      state: "failed",
      message: expect.stringContaining("credit"),
    });
    expect((await me.ai.status()).keys[0]?.problem).toContain("credit");
    expect(await run("sk-invented-slow", 10)).toMatchObject({ state: "working" });
    expect((await me.job(ids[0] ?? "")).score).toBeNull();
    expect(await run("sk-invented-good", 10)).toMatchObject({
      state: "failed",
      message: expect.stringContaining("no resume"),
    });
    await me.putResume({ bytes: new TextEncoder().encode("%PDF-1.7"), fileName: "ada.pdf" });
    expect(await run("sk-invented-good", 10)).toMatchObject({ state: "done", message: null });
    expect((await me.job(ids[0] ?? "")).score).not.toBeNull();
  } finally {
    setSystemTime();
  }
});
