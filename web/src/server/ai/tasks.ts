// Work for the person's own AI. A row says what to do and who has it in hand, and nothing of the resume or the forms:
// what an AI reads is put together when its turn comes, and its answer is checked and kept where it belongs.
import { instructionsFor, readOutput, schemaFor, type TaskKind } from "../../ai-tasks/tasks";
import { ApiError } from "../../contract/errors";
import type { AiProviderId, AiStatus, AiTask, AiTaskInput } from "../../contract/schema";
import { db, type Queryable, transaction } from "../db";
import type { Person } from "../keys";
import { later } from "../later";
import { logFailure } from "../log";
import { unanswered } from "../tsenta/outcome";
import { answering } from "./answer";
import { listComputers, ONLINE, planOffered } from "./computers";
import { listKeys, noteProblem, openKey } from "./keys";
import { AiTrouble, ask, noAnswer } from "./providers";
import { scoring } from "./score";
import { tailoring } from "./tailor";
import type { Work } from "./work";

const AT_ONCE = 2;
const MOST_WAITING = 50;
const TRIES = 3;
/** How long whoever took a task has it to themselves. After that it is taken for lost and handed out again. */
export const SECONDS_TO_ANSWER = 240;
/** A server stops after 300 seconds, and a task begun last still needs its time. */
const TAKES_NEW_FOR = 90_000;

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
  const [keys, computers] = await Promise.all([listKeys(person), listComputers(person)]);
  const onPlan = planOffered() && computers.some(({ online, chatgpt }) => online && chatgpt === "ready");
  const key = keys.find(({ problem }) => !problem) ?? keys[0];
  return {
    active: onPlan ? "chatgpt_plan" : (key?.provider ?? null),
    keys,
    computers,
    chatgptPlanOffered: planOffered(),
  };
}

export async function startTask(person: Person, asked: AiTaskInput): Promise<AiTask> {
  const { active, computers } = await readStatus(person);
  if (!active) {
    const message =
      planOffered() && computers.length > 0
        ? "Your computer cannot take this right now. Run aihawk link there and look at what it says."
        : "Connect your AI first, or add a key for one.";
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
    if (same) return same;
    if (rows.length >= MOST_WAITING) {
      throw new ApiError(429, "too_many_tasks", "Your AI has a lot to do already. Try again when some of it is done.");
    }
    const { rows: added } = await on.query<Row>(
      "INSERT INTO ai_tasks (person_id, input, provider) VALUES ($1, $2, $3) RETURNING id, input, state, message",
      [person.id, JSON.stringify(input), active],
    );
    return added[0] as Row;
  });
  if (active !== "chatgpt_plan") later("ai_tasks", () => runTasks(person));
  return shown(row);
}

/** Whoever waits for a task also gets it going again when the server that had it went away. */
export async function readTask(person: Person, taskId: string): Promise<AiTask> {
  await giveUp(person.id);
  const { rows } = await db().query<Row & { due: boolean }>(
    `SELECT id, input, state, message,
       state IN ('waiting', 'working') AND due_at <= now() AND provider <> 'chatgpt_plan' AS due
     FROM ai_tasks WHERE person_id = $1 AND id::text = $2`,
    [person.id, taskId],
  );
  if (!rows[0]) throw new ApiError(404, "task_not_found", "This task is over. Start it again if you still need it.");
  if (rows[0].due) later("ai_tasks", () => runTasks(person));
  return shown(rows[0]);
}

/** Does what is due for this person with a key of theirs, until nothing is left or the time is up. */
async function runTasks(person: Person): Promise<void> {
  const stop = Date.now() + TAKES_NEW_FOR;
  const worker = async () => {
    while (Date.now() < stop) {
      const task = await claimTask(person, null);
      if (!task) return;
      await run(person, task);
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, worker));
}

/** For the schedule: takes up what was left lying, and forgets what is over. */
export async function sweepTasks(): Promise<void> {
  await giveUp(null);
  await db().query("DELETE FROM ai_tasks WHERE state IN ('done', 'failed') AND created_at < now() - interval '1 day'");
  const { rows } = await db().query<Omit<Person, "keyId">>(
    `SELECT id, email FROM people WHERE id IN (
       SELECT person_id FROM ai_tasks
       WHERE state IN ('waiting', 'working') AND due_at <= now() AND provider <> 'chatgpt_plan')
     LIMIT 20`,
  );
  if (rows.length > 0) later("ai_tasks", () => Promise.all(rows.map((person) => runTasks({ ...person, keyId: "" }))));
}

/** One person's tasks are counted and handed out by one request at a time. */
const alone = (personId: string, on: Queryable) =>
  on.query("SELECT pg_advisory_xact_lock(hashtextextended('ai_tasks' || $1::text, 0))", [personId]);

/** The next task for this computer, or for our own server when there is none. */
export async function claimTask(person: Person, computerId: string | null): Promise<Task | null> {
  return transaction(async (on) => {
    await alone(person.id, on);
    const { rows } = await on.query<Task>(
      `UPDATE ai_tasks SET state = 'working', tries = tries + 1, computer_id = $2,
         due_at = now() + make_interval(secs => ${SECONDS_TO_ANSWER})
       WHERE id = (
         SELECT id FROM ai_tasks
         WHERE person_id = $1 AND state IN ('waiting', 'working') AND due_at <= now() AND tries < ${TRIES}
           AND (provider = 'chatgpt_plan') = ($2::uuid IS NOT NULL)
         ORDER BY created_at, id LIMIT 1
       ) AND (
         SELECT count(*) FROM ai_tasks WHERE person_id = $1 AND state = 'working' AND due_at > now()
       ) < ${AT_ONCE}
       RETURNING id, input, provider, tries`,
      [person.id, computerId],
    );
    return rows[0] ?? null;
  });
}

async function run(person: Person, task: Task): Promise<void> {
  const provider = task.provider as Exclude<AiProviderId, "chatgpt_plan">;
  const { kind } = task.input;
  try {
    const [key, input] = await Promise.all([openKey(person, provider), inputFor(person, task)]);
    const output = await ask(provider, key, kind === "score_jobs" ? "quick" : "careful", {
      name: kind,
      instructions: instructionsFor(kind),
      input: JSON.stringify(input),
      schema: schemaFor(kind),
    });
    await noteProblem(person, provider, null);
    await finish(person, task, output);
  } catch (error) {
    if (error instanceof AiTrouble && error.kind === "key") await noteProblem(person, provider, error.message);
    await fail(task, error);
  }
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

/** Ends what was lost too often, and what waits for a computer that is not there. */
async function giveUp(personId: string | null): Promise<void> {
  await db().query(
    `UPDATE ai_tasks SET state = 'failed', message = 'This took too long. Try again.'
     WHERE state IN ('waiting', 'working') AND due_at <= now() AND tries >= ${TRIES}
       AND ($1::uuid IS NULL OR person_id = $1)`,
    [personId],
  );
  await db().query(
    `UPDATE ai_tasks SET state = 'failed',
       message = 'Your computer did not answer. Run aihawk link there, then try again.'
     WHERE state IN ('waiting', 'working') AND due_at < now() - interval '2 minutes' AND provider = 'chatgpt_plan'
       AND ($1::uuid IS NULL OR person_id = $1)
       AND NOT EXISTS (
         SELECT 1 FROM ai_computers JOIN device_keys ON device_keys.id = key_id
         WHERE device_keys.person_id = ai_tasks.person_id AND ${ONLINE})`,
    [personId],
  );
}
