// A computer at home does the thinking on the person's ChatGPT or Claude plan. It is linked with a code the person types here, and
// then asks us for work: nothing ever connects to it. It gets the kind of a task and its data, never instructions.
// The protocol is in docs/link-protocol.md.
import { randomInt } from "node:crypto";
import { setTimeout as sleep } from "node:timers/promises";
import { TASKS_VERSION } from "../../ai-tasks/tasks";
import type { Visitor } from "../../contract/api";
import { ApiError } from "../../contract/errors";
import type { AiPlan, AiTask, AiTaskInput } from "../../contract/schema";
import { hashSecret, randomSecret } from "../crypto";
import { db, transaction } from "../db";
import { env } from "../env";
import { createKey, type Person } from "../keys";
import { countAgainst } from "../limits";
import { cleanLine } from "../text";
import { linkOffered, offeredPlans, PLAN_NAMES, type PlanState } from "./computers";
import { claimTask, fail, finish, inputFor, SECONDS_TO_ANSWER, shown, type Task } from "./tasks";
import { AiTrouble } from "./trouble";

/** Without letters and digits that are taken for one another, and without vowels, so that no code is a word. */
const LETTERS = "CDFGHJKMNPQRTVWXY34679";
const CODE_LENGTH = 7;
const GOOD_FOR = 600;
const ASK_AGAIN_AFTER = 5;
const LONGEST_WAIT = 25_000;

const FRESH = `link_codes.created_at > now() - interval '${GOOD_FOR} seconds'`;

/** While the website does not offer it, there is nothing at these addresses. */
export function requireOffered(): void {
  if (!linkOffered()) throw new ApiError(404, "not_found", "There is nothing at this address.");
}

export async function startLink({ device, place }: { device: string; place: string | null }, visitor: Visitor) {
  await countAgainst("link_start", visitor.ip);
  await sweepLinks();
  const secret = randomSecret();
  const code = Array.from({ length: CODE_LENGTH }, () => LETTERS[randomInt(LETTERS.length)]).join("");
  await db().query("INSERT INTO link_codes (secret, code, device, place) VALUES ($1, $2, $3, $4)", [
    hashSecret(secret),
    code,
    cleanLine(device),
    place,
  ]);
  return {
    secret,
    code,
    url: new URL("/link", env().SITE_URL).href,
    expiresInSeconds: GOOD_FOR,
    askAgainAfterSeconds: ASK_AGAIN_AFTER,
  };
}

interface LinkRequest {
  code: string;
  device: string;
  place: string | null;
  askedAt: Date;
}

/** What the person reads before they say yes. Null for a code that is wrong, used or too old. */
export async function findLink(person: Person, typed: string): Promise<LinkRequest | null> {
  await countAgainst("link_code", person.id);
  const { rows } = await db().query<LinkRequest>(
    `SELECT code, device, place, created_at AS "askedAt" FROM link_codes
     WHERE code = $1 AND person_id IS NULL AND ${FRESH}`,
    [asCode(typed)],
  );
  return rows[0] ?? null;
}

export async function approveLink(person: Person, typed: string): Promise<boolean> {
  await countAgainst("link_code", person.id);
  const { rowCount } = await db().query(
    `UPDATE link_codes SET person_id = $1 WHERE code = $2 AND person_id IS NULL AND ${FRESH}`,
    [person.id, asCode(typed)],
  );
  return rowCount === 1;
}

const asCode = (typed: string) => typed.toUpperCase().replace(/[^A-Z0-9]/g, "");

/** The key is handed out once, to whoever holds the secret that began this. */
export async function pollLink(secret: string) {
  return transaction(async (on) => {
    const { rows } = await on.query<{ person_id: string | null; device: string; email: string | null }>(
      `SELECT person_id, device, email FROM link_codes LEFT JOIN people ON people.id = person_id
       WHERE secret = $1 AND ${FRESH} FOR UPDATE OF link_codes`,
      [hashSecret(secret)],
    );
    const link = rows[0];
    if (!link) throw new ApiError(404, "code_expired", "This code is no longer good. Run aihawk link again.");
    if (!link.person_id) return { state: "waiting" as const };
    await on.query("DELETE FROM link_codes WHERE secret = $1", [hashSecret(secret)]);
    const { apiKey } = await createKey(link.person_id, link.device, "computer", on);
    return { state: "linked" as const, apiKey, email: link.email };
  });
}

export async function sweepLinks(): Promise<void> {
  await db().query(`DELETE FROM link_codes WHERE NOT ${FRESH}`);
}

export async function greet(person: Person, hello: { tasksVersion: number; plan: AiPlan; state: PlanState }) {
  if (hello.tasksVersion !== TASKS_VERSION) {
    throw new ApiError(409, "update_needed", "AIHawk on this computer is out of date. Update it and link it again.", {
      tasksVersion: TASKS_VERSION,
    });
  }
  requirePlan(hello.plan);
  // A computer that turns to another plan leaves behind what it had in hand for the one before.
  await db().query(
    `INSERT INTO ai_computers (key_id, plan, chatgpt, tasks_version) VALUES ($1, $2, $3, $4)
     ON CONFLICT (key_id) DO UPDATE SET
       plan = excluded.plan, chatgpt = excluded.chatgpt, tasks_version = excluded.tasks_version, seen_at = now()`,
    [person.keyId, hello.plan, hello.state, hello.tasksVersion],
  );
}

/** A computer whose plan is switched off stops, and what waits for that plan ends once the computer is gone. */
function requirePlan(plan: AiPlan): void {
  if (offeredPlans()[plan]) return;
  const others = Object.entries(offeredPlans()).flatMap(([one, on]) => (on ? [PLAN_NAMES[one as AiPlan]] : []));
  throw new ApiError(
    409,
    "plan_not_offered",
    [
      `The website does not take work from a ${PLAN_NAMES[plan]} plan now.`,
      others.length > 0 && `It does from ${others.join(" and ")}.`,
    ]
      .filter(Boolean)
      .join(" "),
  );
}

interface HandedOut {
  taskId: string;
  kind: AiTaskInput["kind"];
  input: object;
  answerWithinSeconds: number;
}

/** Waits for work, looking about once a second. Null when there was none in that time. */
export async function nextTask(person: Person, gone: AbortSignal, wait = LONGEST_WAIT): Promise<HandedOut | null> {
  const until = Date.now() + wait;
  for (;;) {
    const due = await isDue(person);
    if (due) {
      const task = await claimTask(person, person.keyId, due);
      const input = task && (await prepared(person, task));
      if (input) return { taskId: task.id, kind: task.input.kind, input, answerWithinSeconds: SECONDS_TO_ANSWER };
    }
    if (gone.aborted || Date.now() + 1000 > until) return null;
    await sleep(1000);
  }
}

async function prepared(person: Person, task: Task): Promise<object | null> {
  try {
    return await inputFor(person, task);
  } catch (error) {
    await fail(task, error);
    return null;
  }
}

/** Also says that this computer is there, and notices when the person no longer wants it. The plan it works with when
 * there is something for that plan to do, else null. */
async function isDue({ id, keyId }: Person): Promise<AiPlan | null> {
  const { rows } = await db().query<{ plan: AiPlan; due: boolean }>(
    `UPDATE ai_computers SET seen_at = now() WHERE key_id = $2 RETURNING plan, EXISTS (
       SELECT 1 FROM ai_tasks WHERE person_id = $1 AND provider = ai_computers.plan || '_plan'
         AND state IN ('waiting', 'working') AND due_at <= now()) AS due`,
    [id, keyId],
  );
  if (rows[0]) {
    requirePlan(rows[0].plan);
    return rows[0].due ? rows[0].plan : null;
  }
  const { rowCount } = await db().query("SELECT 1 FROM device_keys WHERE id = $1", [keyId]);
  if (rowCount) throw new ApiError(409, "say_hello", "Say hello first.");
  throw new ApiError(401, "signed_out", "This computer is not linked any more. Run aihawk link again.");
}

type Result = { output: unknown } | { problem: "signed_out" | "limit" | "failed" };

const problems = (plan: string) => ({
  signed_out: `Your computer is no longer signed in to ${plan}. Sign in there, then try again.`,
  limit: `Your ${plan} plan is at its limit for now. Try again later.`,
  failed: "Your computer could not finish this. Its terminal says why.",
});

/** Sent a second time, because the answer to the first got lost, it changes nothing and says how the task stands. */
export async function takeResult(person: Person, taskId: string, result: Result): Promise<AiTask> {
  await db().query("UPDATE ai_computers SET seen_at = now() WHERE key_id = $1", [person.keyId]);
  const task = await taskOf(person, taskId);
  if (task.state !== "working") return shown(task);
  try {
    if ("output" in result) await finish(person, task, result.output);
    else {
      if (result.problem !== "failed") {
        await db().query("UPDATE ai_computers SET chatgpt = $2 WHERE key_id = $1", [person.keyId, result.problem]);
      }
      throw new AiTrouble(
        problems(PLAN_NAMES[task.provider === "claude_plan" ? "claude" : "chatgpt"])[result.problem],
        "answer",
      );
    }
  } catch (error) {
    await fail(task, error);
  }
  return shown(await taskOf(person, taskId));
}

async function taskOf(person: Person, taskId: string): Promise<Task & Pick<AiTask, "state" | "message">> {
  const { rows } = await db().query<Task & Pick<AiTask, "state" | "message">>(
    `SELECT id, input, provider, tries, state, message FROM ai_tasks
     WHERE person_id = $1 AND computer_id = $2 AND id::text = $3`,
    [person.id, person.keyId, taskId],
  );
  if (rows[0]) return rows[0];
  throw new ApiError(404, "task_not_found", "This computer does not have this task.");
}
