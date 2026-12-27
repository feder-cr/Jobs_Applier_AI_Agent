// The invented person's own AI, a computer with their plan. It answers after a few seconds, and only when somebody looks,
// like everything here.
import type { AiApi } from "@/contract/api";
import { ApiError } from "@/contract/errors";
import type { AiProviderId, AiStatus, AiTask, AiTaskInput, Job, Score } from "@/contract/schema";

/** Where the work of the AI ends up, which is with the person. */
export interface Desk {
  score(listingId: string, score?: Score): void;
  tailor(listingId: string): void;
  hasResume(): boolean;
  /** False when the questions still open are for the person alone. */
  draft(applicationId: string): boolean;
}

interface Doing {
  task: AiTask;
  input: AiTaskInput;
  provider: AiProviderId;
  begun: number;
}

const TAKES = { score_jobs: 4000, tailor_resume: 6000, draft_answers: 4000 };
const refuse = (status: number, code: string, message: string) => new ApiError(status, code, message);

export class FakeAi implements AiApi {
  private computers: AiStatus["computers"] = [];
  private readonly doing = new Map<string, Doing>();

  /** `settled` is someone who set this up a while ago. */
  constructor(
    private readonly desk: Desk,
    settled: boolean,
  ) {
    if (!settled) return;
    const ago = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString();
    const { chatgpt, claude } = offered();
    if (chatgpt) {
      this.computers.push({
        computerId: "cmp_1",
        name: "ada-laptop",
        online: true,
        lastSeenAt: ago(0),
        plan: "chatgpt",
        state: "ready",
      });
    }
    if (claude) {
      this.computers.push({
        computerId: "cmp_2",
        name: "ada-desktop",
        online: !chatgpt,
        lastSeenAt: ago(chatgpt ? 52 : 0),
        plan: "claude",
        state: "ready",
      });
    }
  }

  async status(): Promise<AiStatus> {
    const plans = offered();
    const working = this.computers.find(({ online, state, plan }) => online && state === "ready" && plans[plan]);
    return { active: working ? `${working.plan}_plan` : null, computers: this.computers, offered: plans };
  }
  async forgetComputer(computerId: string) {
    this.computers = this.computers.filter((one) => one.computerId !== computerId);
    return this.status();
  }

  async start(input: AiTaskInput): Promise<AiTask> {
    const { active } = await this.status();
    if (!active) throw refuse(409, "no_ai", "Connect your AI first.");
    const task: AiTask = { taskId: crypto.randomUUID(), kind: input.kind, state: "waiting", message: null };
    this.doing.set(task.taskId, { task, input, provider: active, begun: Date.now() });
    return task;
  }
  async task(taskId: string) {
    this.settle();
    const doing = this.doing.get(taskId);
    if (!doing) throw refuse(404, "task_not_found", "This task is over. Start it again if you still need it.");
    return doing.task;
  }

  settle() {
    for (const doing of this.doing.values()) {
      const { task, input, begun } = doing;
      if (task.state === "done" || task.state === "failed") continue;
      const message = Date.now() - begun < TAKES[input.kind] ? undefined : this.finish(input);
      if (message === undefined) doing.task = { ...task, state: Date.now() - begun < 800 ? "waiting" : "working" };
      else doing.task = { ...task, state: message ? "failed" : "done", message };
    }
  }

  /** Null when it went well, else what the person reads. */
  private finish(input: AiTaskInput): string | null {
    if (!this.desk.hasResume()) return "There is no resume yet. Add yours as a PDF.";
    if (input.kind === "score_jobs") for (const listingId of input.listingIds) this.desk.score(listingId);
    if (input.kind === "tailor_resume") this.desk.tailor(input.listingId);
    if (input.kind !== "draft_answers" || this.desk.draft(input.applicationId)) return null;
    return "The questions still open here are for you to answer.";
  }

  async saveScores(scores: { listingId: string; score: Score }[]) {
    for (const { listingId, score } of scores) this.desk.score(listingId, score);
    return { saved: scores.length };
  }
  async saveAnswerDrafts(): Promise<never> {
    throw refuse(503, "not_yet", "No app is connected to the invented people.");
  }
}

const offered = (): AiStatus["offered"] => ({
  chatgpt: process.env.CHATGPT_PLAN_LINK !== "off",
  claude: process.env.CLAUDE_PLAN_LINK !== "off",
});

/** What this AI thinks of a job for Ada, who builds backends. */
export function inventedScore({ title }: Pick<Job, "title">): Score {
  if (/backend|platform|python|go\b/i.test(title)) {
    return { value: 4, reason: "Your services in Python and Go are what this team runs. It also asks for Kubernetes." };
  }
  if (/engineer|developer/i.test(title)) {
    return { value: 3, reason: "You know the engineering side. The field this job is about is not in your resume." };
  }
  return { value: 1, reason: "This is another profession than the one your resume shows." };
}
