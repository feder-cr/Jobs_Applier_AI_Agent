// What the pages ask of the person's own AI, apart from how it looks.
import type { AiPlan, AiProviderId, AiStatus, AiTaskInput, DeviceKey, Job } from "@/contract/schema";

/** What one press asks for. Every job counts toward the person's plan, so there is no button for all of them. */
const MOST = 20;
const IN_ONE_TASK = 10; // the contract's

export const PLAN_NAMES: Record<AiPlan, string> = { chatgpt: "ChatGPT", claude: "Claude" };
export const nameOf = (provider: AiProviderId) =>
  `Your ${PLAN_NAMES[provider === "claude_plan" ? "claude" : "chatgpt"]} plan`;

/** "ChatGPT", "Claude", or "ChatGPT or Claude": the plans this site takes work from. */
export const offeredWords = (offered: AiStatus["offered"]) =>
  (Object.keys(PLAN_NAMES) as AiPlan[])
    .filter((plan) => offered[plan])
    .map((plan) => PLAN_NAMES[plan])
    .join(" or ");

/** Whether each plan has a computer that can take work now. Only then does the one linked last decide which plan works. */
export const bothPlansWork = ({ computers, offered }: Pick<AiStatus, "computers" | "offered">) =>
  (Object.keys(PLAN_NAMES) as AiPlan[]).every((plan) =>
    computers.some((one) => one.plan === plan && one.online && one.state === "ready" && offered[plan]),
  );

/** The first jobs of a list that have no score, without those that were applied to. */
export const toScore = (jobs: Pick<Job, "listingId" | "score" | "application">[]): string[] =>
  jobs.flatMap(({ listingId, score, application }) => (score || application ? [] : [listingId])).slice(0, MOST);

export function scoreTasks(listingIds: string[]): AiTaskInput[] {
  const tasks: AiTaskInput[] = [];
  for (let at = 0; at < listingIds.length; at += IN_ONE_TASK) {
    tasks.push({ kind: "score_jobs", listingIds: listingIds.slice(at, at + IN_ONE_TASK) });
  }
  return tasks;
}

/** The page that says how a task goes. Null for a resume: that stands with its job, and another one may be open. */
export function placeOf(asked: AiTaskInput): string | null {
  if (asked.kind === "tailor_resume") return null;
  return asked.kind === "score_jobs" ? "/jobs" : `/applications/${asked.applicationId}/review`;
}

export const DONE: Record<AiTaskInput["kind"], string> = {
  score_jobs: "Your AI has scored the jobs.",
  tailor_resume: "Your AI has made a resume for the job. It goes along only once you approve it.",
  draft_answers: "Your AI has proposed answers. They wait beside the questions.",
};

/** Apps the person let in, by the name each gave itself: "Claude", from "Claude (MCP)". */
export const appsIn = (keys: DeviceKey[]) =>
  keys.flatMap(({ device, keyId, lastUsedAt }) => {
    const [, name] = /^(.+) \(MCP\)$/.exec(device) ?? [];
    return name ? [{ keyId, name, lastUsedAt }] : [];
  });
