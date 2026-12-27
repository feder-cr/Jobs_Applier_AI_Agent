import { expect, setSystemTime, test } from "bun:test";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";
import { aiTaskInput } from "@/contract/schema";
import { appsIn, bothPlansWork, nameOf, offeredWords, placeOf, scoreTasks, toScore } from "./ai-work";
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

test("the plans go by their own names, in plain words", () => {
  expect(nameOf("chatgpt_plan")).toBe("Your ChatGPT plan");
  expect(nameOf("claude_plan")).toBe("Your Claude plan");
  expect(offeredWords({ chatgpt: true, claude: true })).toBe("ChatGPT or Claude");
  expect(offeredWords({ chatgpt: false, claude: true })).toBe("Claude");
  expect(offeredWords({ chatgpt: false, claude: false })).toBe("");
});

test("the computer linked last is said to decide only when a computer on each plan could do the work", () => {
  const on = { chatgpt: true, claude: true };
  const computer = (plan: "chatgpt" | "claude", rest = {}) => ({
    computerId: plan,
    name: plan,
    online: true,
    lastSeenAt: "",
    plan,
    state: "ready" as const,
    ...rest,
  });
  expect(bothPlansWork({ computers: [computer("claude"), computer("chatgpt")], offered: on })).toBe(true);
  expect(bothPlansWork({ computers: [computer("chatgpt")], offered: on })).toBe(false);
  // The one linked last is closed, at its limit, signed out, or its plan is switched off.
  for (const claude of [
    computer("claude", { online: false }),
    computer("claude", { state: "limit" }),
    computer("claude", { state: "signed_out" }),
  ]) {
    expect(bothPlansWork({ computers: [claude, computer("chatgpt")], offered: on })).toBe(false);
  }
  expect(
    bothPlansWork({ computers: [computer("claude"), computer("chatgpt")], offered: { chatgpt: true, claude: false } }),
  ).toBe(false);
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

test("the invented AI is a computer with a plan, which needs a resume and takes a few seconds", async () => {
  const fresh = new FakePerson("new.person@example.com");
  const asked = { kind: "score_jobs" as const, listingIds: ["lst_001", "lst_002"] };
  await expect(fresh.ai.start(asked)).rejects.toMatchObject({ code: "no_ai", message: "Connect your AI first." });
  process.env.CHATGPT_PLAN_LINK = "off";
  try {
    const me = new FakePerson("ada@example.com");
    expect(await me.ai.status()).toMatchObject({
      active: "claude_plan",
      offered: { chatgpt: false, claude: true },
      computers: [{ name: "ada-desktop", plan: "claude", online: true, state: "ready" }],
    });
    const { taskId } = await me.ai.start(asked);
    later(1);
    expect(await me.ai.task(taskId)).toMatchObject({ state: "working" });
    later(10);
    expect(await me.ai.task(taskId)).toMatchObject({ state: "done", message: null });
    expect((await me.job("lst_001")).score).not.toBeNull();
    expect((await me.ai.forgetComputer("cmp_2")).active).toBeNull();
  } finally {
    delete process.env.CHATGPT_PLAN_LINK;
    setSystemTime();
  }
});
