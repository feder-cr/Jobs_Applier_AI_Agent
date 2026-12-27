// Applies db/migrations/*.sql in the order of their names, each one once and whole: `bun run migrate`.
import { readdir, readFile } from "node:fs/promises";
import { Client } from "pg";

const folder = new URL("./migrations/", import.meta.url);
const LOCK = 7_231_402; // any number, the same in every run: two deploys at once take turns

export async function migrate(databaseUrl: string): Promise<string[]> {
  const files = (await readdir(folder)).filter((name) => name.endsWith(".sql")).sort();
  const applied: string[] = [];
  const client = new Client({ connectionString: databaseUrl });
  await client.connect();
  try {
    for (const file of files) {
      // The lock belongs to the transaction and not to the session, so this also works through a connection pooler.
      await client.query("BEGIN");
      await client.query("SELECT pg_advisory_xact_lock($1)", [LOCK]);
      await client.query(
        "CREATE TABLE IF NOT EXISTS migrations (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())",
      );
      const { rowCount } = await client.query("INSERT INTO migrations (name) VALUES ($1) ON CONFLICT DO NOTHING", [
        file,
      ]);
      if (rowCount) {
        await client.query(await readFile(new URL(file, folder), "utf8")).catch((error: Error) => {
          throw new Error(`${file} was not applied: ${error.message}`, { cause: error });
        });
        applied.push(file);
      }
      await client.query("COMMIT");
    }
  } finally {
    await client.end(); // without a COMMIT, Postgres undoes the file that failed
  }
  return applied;
}

if (import.meta.main) {
  const databaseUrl = process.env.DATABASE_URL;
  if (!databaseUrl) throw new Error("Set DATABASE_URL to the database to migrate.");
  const applied = await migrate(databaseUrl);
  console.log(applied.length > 0 ? `Applied ${applied.join(", ")}` : "The database is up to date.");
}
