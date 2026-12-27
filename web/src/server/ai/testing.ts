// For tests: a linked computer whose plan answers what the test tells it to. It asks for work and sends its answers as
// the program on a person's computer does, without HTTP.
import { afterEach, beforeEach } from "bun:test";
import { TASKS_VERSION } from "../../ai-tasks/tasks";
import type { AiPlan, AiTask } from "../../contract/schema";
import { createKey, findKey, type Person } from "../keys";
import type { SignedInPerson } from "../testing";
import { greet, nextTask, takeResult } from "./link";

export interface Asked {
  taskId: string;
  kind: string;
  /** What the person gave and what strangers wrote, as the computer got it. */
  // biome-ignore lint/suspicious/noExplicitAny: it depends on the task.
  input: any;
}
type Problem = { problem: "signed_out" | "limit" | "failed" };
type Reply = object | Problem | ((asked: Asked) => object | Promise<object>);

/** Call it once in a test file. What is in `replies` is given to the next tasks in turn. Both plans are offered. */
export function fakeComputers() {
  const fake = { asked: [] as Asked[], replies: [] as Reply[] };
  beforeEach(() => {
    process.env.CHATGPT_PLAN_LINK = "on";
    process.env.CLAUDE_PLAN_LINK = "on";
    fake.asked = [];
    fake.replies = [];
  });
  afterEach(() => {
    delete process.env.CHATGPT_PLAN_LINK;
    delete process.env.CLAUDE_PLAN_LINK;
  });
  return fake;
}

/** Links a computer to the person, and says that its plan is ready. */
export async function withComputer(someone: SignedInPerson, plan: AiPlan = "chatgpt"): Promise<Person> {
  const { apiKey } = await createKey(someone.person.id, `${plan} laptop`, "computer");
  const computer = await findKey(apiKey, "computer");
  if (!computer) throw new Error("A computer key opens the computer's addresses.");
  await greet(computer, { tasksVersion: TASKS_VERSION, plan, state: "ready" });
  return computer;
}

/** The computer takes the next task, if one is due, and answers it with the next reply. Null when it got none. */
export async function work(fake: ReturnType<typeof fakeComputers>, computer: Person): Promise<AiTask | null> {
  const task = await nextTask(computer, new AbortController().signal, 0);
  if (!task) return null;
  const asked = { taskId: task.taskId, kind: task.kind, input: task.input };
  fake.asked.push(asked);
  const reply = fake.replies.shift();
  if (!reply) throw new Error("A test asked more of a computer than it has replies for.");
  const answer = typeof reply === "function" ? await reply(asked) : reply;
  return takeResult(computer, task.taskId, "problem" in answer ? (answer as Problem) : { output: answer });
}
