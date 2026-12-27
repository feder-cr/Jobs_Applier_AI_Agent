// Computers a person linked, where their own ChatGPT or Claude plan does the thinking.
import { ApiError } from "../../contract/errors";
import type { AiPlan, AiProviderId, AiStatus } from "../../contract/schema";
import { db } from "../db";
import { env } from "../env";
import type { Person } from "../keys";

export type PlanState = AiStatus["computers"][number]["state"];

/** Which plans this site takes work from. Both are on, and each has a switch that stops it. */
export const offeredPlans = (): AiStatus["offered"] => ({
  chatgpt: env().CHATGPT_PLAN_LINK === "on",
  claude: env().CLAUDE_PLAN_LINK === "on",
});

/** Whether this site lets people link a computer at all. */
export const linkOffered = (): boolean => Object.values(offeredPlans()).some(Boolean);

export const PLAN_NAMES: Record<AiPlan, string> = { chatgpt: "ChatGPT", claude: "Claude" };
export const providerOf = (plan: AiPlan): AiProviderId => `${plan}_plan`;

/** A computer asks for work without a pause. One that has none in hand and has not asked for a minute is not there. */
export const ONLINE = `(ai_computers.seen_at > now() - interval '1 minute' OR EXISTS (
  SELECT 1 FROM ai_tasks WHERE computer_id = ai_computers.key_id AND state = 'working' AND due_at > now()))`;

/** The one linked last comes first. It does the work when it can, so that the plan in use stays put. */
export async function listComputers(person: Person): Promise<AiStatus["computers"]> {
  const { rows } = await db().query<{
    id: string;
    device: string;
    online: boolean;
    seen_at: Date;
    plan: AiPlan;
    state: PlanState;
  }>(
    `SELECT key_id AS id, device, ${ONLINE} AS online, seen_at, plan, chatgpt AS state
     FROM ai_computers JOIN device_keys ON device_keys.id = key_id
     WHERE person_id = $1 ORDER BY device_keys.created_at DESC, key_id`,
    [person.id],
  );
  return rows.map(({ id, device, online, seen_at, plan, state }) => ({
    computerId: id,
    name: device,
    online,
    lastSeenAt: seen_at.toISOString(),
    plan,
    state,
  }));
}

/** Its key ends with it, so the program there has to be linked again. */
export async function forgetComputer(person: Person, computerId: string): Promise<void> {
  const { rowCount } = await db().query(
    "DELETE FROM device_keys WHERE person_id = $1 AND scope = 'computer' AND id::text = $2",
    [person.id, computerId],
  );
  if (!rowCount) throw new ApiError(404, "computer_not_found", "This computer is not linked any more.");
}
