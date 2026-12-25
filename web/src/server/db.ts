import { Pool, type PoolClient } from "pg";
import { env } from "./env";
import { logFailure } from "./log";

/** What a query runs on: the pool, or the one connection of a transaction. */
export type Queryable = Pool | PoolClient;

let pool: Pool | null = null;

export function db(): Pool {
  if (!pool) {
    pool = new Pool({
      connectionString: env().DATABASE_URL,
      // Every running instance of the server has a pool of its own, and Postgres has one limit for all of them.
      max: 5,
      idleTimeoutMillis: 10_000,
      connectionTimeoutMillis: 10_000,
      // Counted here and not by Postgres: connection poolers refuse statement_timeout as a connection setting.
      query_timeout: 20_000,
      allowExitOnIdle: true,
    });
    // A connection that breaks while idle is replaced by itself. Unheard, the event would end the process.
    pool.on("error", (error) => logFailure("database_connection_lost", error));
  }
  return pool;
}

export async function transaction<T>(work: (client: PoolClient) => Promise<T>): Promise<T> {
  const client = await db().connect();
  try {
    await client.query("BEGIN");
    const result = await work(client);
    await client.query("COMMIT");
    client.release();
    return result;
  } catch (error) {
    // A connection that cannot even roll back is thrown away, so that no later request finds itself in this transaction.
    await client.query("ROLLBACK").then(
      () => client.release(),
      (broken: Error) => client.release(broken),
    );
    throw error;
  }
}

/**
 * One at a time for each person, until the transaction ends. Whatever changes more than one of their tables does this
 * first, so that no two of them wait for each other.
 */
export async function holdPerson(personId: string, on: Queryable): Promise<void> {
  await on.query("SELECT 1 FROM people WHERE id = $1 FOR NO KEY UPDATE", [personId]);
}

export async function closeDb(): Promise<void> {
  const closing = pool;
  pool = null;
  await closing?.end();
}
