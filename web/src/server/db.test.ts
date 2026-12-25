import { expect, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { migrate } from "../../db/migrate";
import { db, transaction } from "./db";
import { signedInPerson, testServer } from "./testing";

testServer();

const count = async (table: string) => (await db().query(`SELECT count(*)::int AS n FROM ${table}`)).rows[0].n;

test("migrations run once, also when two deploys start together", async () => {
  const url = process.env.DATABASE_URL ?? "";
  const applied = await count("migrations");
  expect(applied).toBeGreaterThanOrEqual(2);
  expect(await migrate(url)).toEqual([]);

  await db().query("DROP SCHEMA public CASCADE");
  await db().query("CREATE SCHEMA public");
  const both = await Promise.all([migrate(url), migrate(url)]);
  expect(both.flat()).toHaveLength(applied);
  expect(await count("migrations")).toBe(applied);
});

test("a transaction keeps all of its changes or none, and gives its connection back", async () => {
  const add = "INSERT INTO rate_limits (key, count, ends_at) VALUES ($1, 1, now())";
  await transaction((client) => client.query(add, ["kept"]));
  for (let round = 0; round < 8; round++) {
    const failing = transaction(async (client) => {
      await client.query(add, [`undone-${round}`]);
      throw new Error("changed my mind");
    });
    await expect(failing).rejects.toThrow("changed my mind");
  }
  const { rows } = await db().query("SELECT key FROM rate_limits");
  expect(rows).toEqual([{ key: "kept" }]);
});

test("one live attempt for each person and job, and one live decision for each form", async () => {
  const [jane, john] = [await signedInPerson(), await signedInPerson("john.roe@example.com")];
  const attempt = async (personId: string) => {
    const { rows } = await db().query(
      `INSERT INTO applications (person_id, request_id, job_key, review, request)
       VALUES ($1, $2, 'listing:job_austin', true, '\\x00') RETURNING id`,
      [personId, randomUUID()],
    );
    return rows[0].id as string;
  };
  const first = await attempt(jane.person.id);
  await attempt(john.person.id);
  await expect(attempt(jane.person.id)).rejects.toThrow("applications_one_live_attempt");
  await db().query("UPDATE applications SET blocks_job = false WHERE id = $1", [first]);
  const second = await attempt(jane.person.id);

  const decide = (outcome: string) =>
    db().query(
      `INSERT INTO review_decisions (application_id, review_id, decision, content, key_id, outcome)
       VALUES ($1, 'r1', 'approve', '\\x00', $2, $3)`,
      [second, jane.person.keyId, outcome],
    );
  await decide("refused");
  await decide("sending");
  await expect(decide("sending")).rejects.toThrow("review_decisions_one_live");
});

test("a deleted person leaves nothing behind", async () => {
  const { person } = await signedInPerson("gone@example.com");
  const { rows } = await db().query(
    `INSERT INTO resume_versions (person_id, file_name, bytes, sha256, pdf)
     VALUES ($1, 'Gone.pdf', 1, '\\x00', '\\x00') RETURNING id`,
    [person.id],
  );
  await db().query("INSERT INTO profiles (person_id, resume_version_id) VALUES ($1, $2)", [person.id, rows[0].id]);
  await db().query(
    `INSERT INTO applications (person_id, request_id, job_key, review, request, resume_version_id)
     VALUES ($1, $2, 'listing:job_austin', true, '\\x00', $3)`,
    [person.id, randomUUID(), rows[0].id],
  );
  await db().query("DELETE FROM people WHERE id = $1", [person.id]);
  for (const table of ["device_keys", "profiles", "resume_versions", "applications"]) {
    const left = await db().query(`SELECT 1 FROM ${table} WHERE person_id = $1`, [person.id]);
    expect(left.rowCount).toBe(0);
  }
});
