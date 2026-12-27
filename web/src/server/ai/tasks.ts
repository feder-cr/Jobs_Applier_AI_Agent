// Work for the person's own AI, which is their ChatGPT or Claude plan on a computer of theirs. A row says what to do
// and which computer has it in hand, and nothing of the resume or the forms: what an AI reads is put together when its
// turn comes, and its answer is checked and kept where it belongs.
import { readOutput, type TaskKind } from "../../ai-tasks/tasks";
import { ApiError } from "../../contract/errors";
import type { AiPlan, AiProviderId, AiStatus, AiTask, AiTaskInput } from "../../contract/schema";
import { db, type Queryable, transaction } from "../db";
import type { Person } from "../keys";
import { logFailure } from "../log";
import { unanswered } from "../tsenta/outcome";
import { answering } from "./answer";
import { linkOffered, listComputers, ONLINE, offeredPlans, providerOf } from "./computers";
import { scoring } from "./score";
import { tailoring } from "./tailor";
import { AiTrouble, noAnswer } from "./trouble";
import type { Work } from "./work";

const AT_ONCE = 2;
const MOST_WAITING = 50;
const TRIES = 3;
/** How long whoever took a task has it to themselves. After that it is taken for lost and handed out again. */
export const SECONDS_TO_ANSWER = 240;

export interface Task {
  id: string;
  input: AiTaskInput;
  provider: AiProviderId;
  /** Which try this is, so that one that was taken for lost no longer speaks for the task. */
  tries: number;
}
type Row = Pick<Task, "id" | "input"> & { state: AiTask["state"]; message: string | null };

/** Put together when it is asked for: these files import one another, and none may need another while it loads. */
function workFor({ kind }: AiTaskInput): Work<TaskKind> {
  const work: { [Kind in TaskKind]: Work<Kind> } = {
    score_jobs: scoring,
    tailor_resume: tailoring,
    draft_answers: answering,
  };
  return work[kind] as unknown as Work<TaskKind>;
}

export const shown = ({ id, input, state, message }: Row): AiTask => ({ taskId: id, kind: input.kind, state, message });

export async function readStatus(person: Person): Promise<AiStatus> {
  const offered = offeredPlans();
  const computers = await listComputers(person);
  // The one linked last, of those that can take work now.
  const working = computers.find(({ online, state, plan }) => online && state === "ready" && offered[plan]);
  return { active: working ? providerOf(working.plan) : null, computers, offered };
}

export async function startTask(person: Person, asked: AiTaskInput): Promise<AiTask> {
  const { active, computers } = await readStatus(person);
  if (!active) {
    const message =
      linkOffered() && computers.length > 0
        ? "Your computer cannot take this right now. Your AI says why."
        : "Connect your AI first.";
    throw new ApiError(409, "no_ai", message);
  }
  const input = asked.kind === "score_jobs" ? { ...asked, listingIds: [...new Set(asked.listingIds)] } : asked;
  const row = await transaction(async (on) => {
    await alone(person.id, on);
    const { rows } = await on.query<Row & { same: boolean }>(
      `SELECT id, input, state, message, input = $2::jsonb AS same FROM ai_tasks
       WHERE person_id = $1 AND state IN ('waiting', 'working')`,
      [person.id, JSON.stringify(input)],
    );
    const same = rows.find((one) => one.same);
    if (same) {
      // Asked of another plan, and nobody has it in hand: it goes to the plan in use now. One in hand ends by itself.
      await on.query("UPDATE ai_tasks SET provider = $2 WHERE id = $1 AND state = 'waiting'", [same.id, active]);
      return same;
    }
    if (rows.length >= MOST_WAITING) {
      throw new ApiError(429, "too_many_tasks", "Your AI has a lot to do already. Try again when some of it is done.");
    }
    const { rows: added } = await on.query<Row>(
      "INSERT INTO ai_tasks (person_id, input, provider) VALUES ($1, $2, $3) RETURNING id, input, state, message",
      [person.id, JSON.stringify(input), active],
    );
    return added[0] as Row;
  });
  return shown(row);
}

/** Whoever waits for a task also ends it when its computer went away. */
export async function readTask(person: Person, taskId: string): Promise<AiTask> {
  await giveUp(person.id);
  const { rows } = await db().query<Row>(
    "SELECT id, input, state, message FROM ai_tasks WHERE person_id = $1 AND id::text = $2",
    [person.id, taskId],
  );
  if (!rows[0]) throw new ApiError(404, "task_not_found", "This task is over. Start it again if you still need it.");
  return shown(rows[0]);
}

/** For the schedule: ends what was left lying, and forgets what is over. */
export async function sweepTasks(): Promise<void> {
  await giveUp(null);
  await db().query("DELETE FROM ai_tasks WHERE state IN ('done', 'failed') AND created_at < now() - interval '1 day'");
}

/** One person's tasks are counted and handed out by one request at a time. */
const alone = (personId: string, on: Queryable) =>
  on.query("SELECT pg_advisory_xact_lock(hashtextextended('ai_tasks' || $1::text, 0))", [personId]);

/** The next task for this computer, of the plan it works with. */
export async function claimTask(person: Person, computerId: string, plan: AiPlan): Promise<Task | null> {
  return transaction(async (on) => {
    await alone(person.id, on);
    const { rows } = await on.query<Task>(
      `UPDATE ai_tasks SET state = 'working', tries = tries + 1, computer_id = $2,
         due_at = now() + make_interval(secs => ${SECONDS_TO_ANSWER})
       WHERE id = (
         SELECT id FROM ai_tasks
         WHERE person_id = $1 AND state IN ('waiting', 'working') AND due_at <= now() AND tries < ${TRIES}
           AND provider = $3
         ORDER BY created_at, id LIMIT 1
       ) AND (
         SELECT count(*) FROM ai_tasks WHERE person_id = $1 AND state = 'working' AND due_at > now()
       ) < ${AT_ONCE}
       RETURNING id, input, provider, tries`,
      [person.id, computerId, providerOf(plan)],
    );
    return rows[0] ?? null;
  });
}

export const inputFor = (person: Person, { input }: Task): Promise<object> => workFor(input).input(person, input);

/** Checks an answer, whoever gave it, and keeps what it is worth. Throws what the person should read when it is none. */
export async function finish(person: Person, { id, input, tries }: Task, output: unknown): Promise<void> {
  const answer = readOutput(input.kind, output);
  if (!answer) throw noAnswer();
  // An AI takes its time. Meanwhile the person can have deleted their data, or another try has taken this over.
  const { rowCount } = await db().query("SELECT 1 FROM ai_tasks WHERE id = $1 AND tries = $2 AND state = 'working'", [
    id,
    tries,
  ]);
  if (!rowCount) return;
  await workFor(input).save(person, input, answer);
  await db().query("UPDATE ai_tasks SET state = 'done' WHERE id = $1 AND tries = $2 AND state = 'working'", [
    id,
    tries,
  ]);
}

/** Tried again in a while when that may help, else over. */
export async function fail({ id, tries }: Task, error: unknown): Promise<void> {
  const { message, again } = about(error);
  const over = !again || tries >= TRIES;
  await db().query(
    `UPDATE ai_tasks SET state = $3, message = $4, due_at = now() + make_interval(secs => $5)
     WHERE id = $1 AND tries = $2 AND state = 'working'`,
    [id, tries, over ? "failed" : "waiting", over ? message : null, 30 * tries],
  );
}

function about(error: unknown): { message: string; again: boolean } {
  if (error instanceof AiTrouble) return { message: error.message, again: error.kind === "soon" };
  const known = error instanceof ApiError ? error : unanswered(error);
  if (known) return { message: known.message, again: known.status === 503 || known.code === "rate_limited" };
  logFailure("ai_task_failed", error);
  return { message: "AIHawk could not finish this. Try again in a minute.", again: true };
}

/** Ends what was lost too often, what waits for a computer that is not there, and what was left from before. */
async function giveUp(personId: string | null): Promise<void> {
  await db().query(
    `UPDATE ai_tasks SET state = 'failed', message = 'This took too long. Try again.'
     WHERE state IN ('waiting', 'working') AND due_at <= now() AND tries >= ${TRIES}
       AND ($1::uuid IS NULL OR person_id = $1)`,
    [personId],
  );
  await db().query(
    `UPDATE ai_tasks SET state = 'failed',
       message = 'Your computer did not answer. Connect it again under Your AI, then try again.'
     WHERE state IN ('waiting', 'working') AND due_at < now() - interval '2 minutes'
       AND ($1::uuid IS NULL OR person_id = $1)
       AND NOT EXISTS (
         SELECT 1 FROM ai_computers JOIN device_keys ON device_keys.id = key_id
         WHERE device_keys.person_id = ai_tasks.person_id AND ai_tasks.provider = ai_computers.plan || '_plan'
           AND ${ONLINE})`,
    [personId],
  );
}
