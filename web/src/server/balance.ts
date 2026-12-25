// How many applications a person can still send. The free ones go first, then what they bought.
import type { Account } from "../contract/schema";
import { db, holdPerson, type Queryable } from "./db";
import { FREE_APPLICATIONS } from "./offer";

export type Left = Account["applicationsLeft"];

export async function readLeft(personId: string, on: Queryable = db()): Promise<Left> {
  const { rows } = await on.query<{ spent: number; bought: number }>(
    `SELECT spent, (SELECT coalesce(sum(applications - taken_back), 0)::int FROM purchases
       WHERE person_id = people.id AND status <> 'pending') AS bought
     FROM people WHERE id = $1`,
    [personId],
  );
  const { spent, bought } = rows[0] ?? { spent: 0, bought: 0 };
  const free = Math.max(0, FREE_APPLICATIONS - spent);
  const paid = Math.max(0, bought - Math.max(0, spent - FREE_APPLICATIONS));
  return { free, paid, total: free + paid };
}

/** The same, and it stays so until the transaction ends: whoever takes or takes back asks here first. */
export async function holdLeft(personId: string, on: Queryable): Promise<Left> {
  await holdPerson(personId, on);
  return readLeft(personId, on);
}

/** For applications written down in the same transaction, after `holdLeft`. */
export async function take(personId: string, applications: number, on: Queryable): Promise<void> {
  await on.query("UPDATE people SET spent = spent + $2 WHERE id = $1", [personId, applications]);
}

/**
 * Once for each application, however often it is called, and after `holdLeft`. One that was on its way when its money
 * went back is not theirs again: it goes to the refund that could not take it then.
 */
export async function giveBack(applicationId: string, on: Queryable): Promise<void> {
  await on.query(
    `WITH given AS (UPDATE applications SET counted = false WHERE id = $1 AND counted RETURNING person_id, created_at),
     owed AS (UPDATE purchases SET taken_back = taken_back + 1 WHERE id = (
       SELECT purchases.id FROM purchases JOIN given USING (person_id)
       WHERE refunded > taken_back AND refunded_at > given.created_at ORDER BY refunded_at LIMIT 1))
     UPDATE people SET spent = spent - 1 FROM given WHERE people.id = given.person_id`,
    [applicationId],
  );
}
