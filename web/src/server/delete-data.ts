import type { Deleted } from "../contract/schema";
import { eraseAi } from "./ai";
import { db, holdPerson, transaction } from "./db";
import { inTurn } from "./in-turn";
import type { Person } from "./keys";
import { log, logFailure } from "./log";
import { eraseResumes } from "./resume";
import { serviceFor } from "./tsenta/client";
import { unanswered } from "./tsenta/outcome";

const AT_ONCE = 10;
/** Longer than one call to the API takes, so that two never run at the same time. */
const ASK_AGAIN = "now() + interval '2 minutes'";

/**
 * Erases what the person gave and what came of it: here at once, and at the service behind us as soon as nothing of
 * theirs is being sent any more. The account, its keys, what was used and what was bought stay.
 */
export async function deleteData(person: Person): Promise<Deleted> {
  const asked = await transaction(async (on) => {
    await holdPerson(person.id, on);
    const { rowCount: first } = await on.query(
      `UPDATE people SET delete_due_at = ${ASK_AGAIN} WHERE id = $1 AND delete_due_at IS NULL`,
      [person.id],
    );
    await eraseResumes(person.id, on);
    await eraseAi(person.id, on);
    const { rows } = await on.query<{ state: string }>(
      "DELETE FROM applications WHERE person_id = $1 RETURNING state",
      [person.id],
    );
    for (const table of ["profiles", "inbox_messages", "resume_versions"]) {
      await on.query(`DELETE FROM ${table} WHERE person_id = $1`, [person.id]);
    }
    return { first, leaving: rows.some(({ state }) => state === "accepting") };
  });
  log("data_deleted", { person: person.id });
  if (!asked.first) return { done: false };
  // An application that is leaving at this moment can arrive there after this, so it is asked once more later.
  return { done: (await eraseThere(person.id)) && !asked.leaving && (await finished(person.id)) };
}

/** Asks again for what could not be erased there before. Called every minute. */
export async function finishDeletions(): Promise<void> {
  const { rows } = await db().query<{ id: string }>(
    `WITH due AS (
       SELECT id FROM people WHERE delete_due_at <= now()
       ORDER BY delete_due_at LIMIT $1 FOR UPDATE SKIP LOCKED
     )
     UPDATE people SET delete_due_at = ${ASK_AGAIN} FROM due WHERE people.id = due.id
     RETURNING people.id`,
    [AT_ONCE],
  );
  const results = await inTurn(rows, AT_ONCE, async ({ id }) => (await eraseThere(id)) && finished(id));
  for (const result of results) {
    if (result.status === "rejected") logFailure("deletion_not_finished", result.reason);
  }
}

async function eraseThere(personId: string): Promise<boolean> {
  try {
    await serviceFor(personId).deleteMember();
    return true;
  } catch (error) {
    if (!unanswered(error)) throw error;
    logFailure("deletion_not_finished", error, { person: personId });
    return false;
  }
}

async function finished(personId: string): Promise<true> {
  await db().query("UPDATE people SET delete_due_at = NULL WHERE id = $1", [personId]);
  return true;
}
