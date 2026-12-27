// AIHawk keys: one for each browser, terminal, agent or linked computer a person signed in on.
import { ApiError } from "../contract/errors";
import type { DeviceKey } from "../contract/schema";
import { hashSecret, randomSecret } from "./crypto";
import { db, type Queryable } from "./db";

/**
 * `person` may do all a person can. `computer` may only take and answer AI tasks. `agent` is an app that was let in: its
 * key opens nothing, because the app comes with tokens of its own. See `findAgent`.
 */
type Scope = "person" | "computer" | "agent";

/** The person behind a request, and the key they came with. */
export interface Person {
  id: string;
  email: string;
  keyId: string;
}

/** The key itself is shown this once and never stored. */
export async function createKey(
  personId: string,
  device: string,
  scope: Scope,
  on: Queryable = db(),
): Promise<{ apiKey: string; keyId: string }> {
  const apiKey = `ahk_${randomSecret()}`;
  const { rows } = await on.query<{ id: string }>(
    "INSERT INTO device_keys (person_id, hash, scope, device) VALUES ($1, $2, $3, $4) RETURNING id",
    [personId, hashSecret(apiKey), scope, device],
  );
  return { apiKey, keyId: (rows[0] as { id: string }).id };
}

/**
 * The person a key belongs to, or null. The caller names the one scope it serves, so a key made for something narrower
 * opens nothing by accident.
 */
export async function findKey(apiKey: string, scope: Scope): Promise<Person | null> {
  if (!/^ahk_[\w-]{43}$/.test(apiKey)) return null;
  const { rows } = await db().query<Person>(
    `WITH used AS (
       UPDATE device_keys SET last_used_at = now()
       WHERE hash = $1 AND scope = $2 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
     )
     SELECT people.id, people.email, device_keys.id AS "keyId"
     FROM device_keys JOIN people ON people.id = device_keys.person_id
     WHERE device_keys.hash = $1 AND device_keys.scope = $2`,
    [hashSecret(apiKey), scope],
  );
  return rows[0] ?? null;
}

export async function listKeys(person: Person): Promise<DeviceKey[]> {
  const { rows } = await db().query<{ id: string; device: string; created_at: Date; last_used_at: Date | null }>(
    "SELECT id, device, created_at, last_used_at FROM device_keys WHERE person_id = $1 ORDER BY created_at DESC, id",
    [person.id],
  );
  return rows.map((row) => ({
    keyId: row.id,
    device: row.device,
    createdAt: row.created_at.toISOString(),
    lastUsedAt: row.last_used_at?.toISOString() ?? null,
    current: row.id === person.keyId,
  }));
}

/** For the schedule: a browser forgets its key after 180 days, and what nobody used for as long opens nothing any more. */
export async function sweepKeys(): Promise<void> {
  await db().query(
    "DELETE FROM device_keys WHERE scope = 'person' AND coalesce(last_used_at, created_at) < now() - interval '180 days'",
  );
}

export async function revokeKey(person: Person, keyId: string): Promise<void> {
  // Compared as text, because what arrives in an address need not be a UUID.
  const { rowCount } = await db().query("DELETE FROM device_keys WHERE person_id = $1 AND id::text = $2", [
    person.id,
    keyId === "current" ? person.keyId : keyId,
  ]);
  if (!rowCount) throw new ApiError(404, "key_not_found", "This device is not signed in any more.");
}
