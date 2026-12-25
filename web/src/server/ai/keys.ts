// Keys a person gave for an AI service. Each is tried once before it is kept, sealed, and never shown again.
import { ApiError } from "../../contract/errors";
import type { AiKeyInput, AiKeyProvider, AiStatus } from "../../contract/schema";
import { open, seal } from "../crypto";
import { db } from "../db";
import type { Person } from "../keys";
import { countAgainst } from "../limits";
import { AiTrouble, checkKey, nameOf } from "./providers";

const KEY = "ai-key";

export async function setKey(person: Person, { provider, key }: AiKeyInput): Promise<void> {
  refuseSignIn(key);
  // A key sent to the wrong company is a key given away.
  const maker = key.startsWith("sk-ant-") ? "anthropic" : key.startsWith("sk-or-") ? "openrouter" : null;
  if (maker && maker !== provider) {
    throw new ApiError(422, "key_refused", `This is a key for ${nameOf(maker)}. Choose ${nameOf(maker)} for it.`);
  }
  await countAgainst("ai_key", person.id);
  try {
    await checkKey(provider, key);
  } catch (error) {
    if (!(error instanceof AiTrouble)) throw error;
    if (error.kind === "soon") throw new ApiError(503, "unavailable", error.message);
    throw new ApiError(422, "key_refused", error.message);
  }
  await db().query(
    `INSERT INTO ai_keys (person_id, provider, key, last_four) VALUES ($1, $2, $3, $4)
     ON CONFLICT (person_id, provider) DO UPDATE SET
       key = excluded.key, last_four = excluded.last_four, problem = NULL, added_at = now()`,
    [person.id, provider, seal(KEY, person.id, key), key.slice(-4)],
  );
}

/** Someone's plan at Claude or ChatGPT is for their own apps. We take no sign-in of either, however it got here. */
function refuseSignIn(key: string): void {
  const claude = /^sk-ant-(oat|ort|sid)|^sessionKey=|claudeAiOauth/.test(key);
  if (claude) {
    throw new ApiError(422, "not_a_key", "That is a Claude sign-in, not a key. Use Connect Claude instead.");
  }
  if (/^eyJ[\w-]+\.|access_token|refresh_token|session-token/.test(key)) {
    throw new ApiError(
      422,
      "not_a_key",
      "That is a sign-in, not a key, and it should stay on your computer. Connect Claude or ChatGPT to AIHawk instead.",
    );
  }
  if (!/^[\w.:-]+$/.test(key)) {
    throw new ApiError(422, "not_a_key", "That is not a key. Copy it once more, with nothing before or after it.");
  }
}

export async function deleteKey(person: Person, provider: AiKeyProvider): Promise<void> {
  await db().query("DELETE FROM ai_keys WHERE person_id = $1 AND provider = $2", [person.id, provider]);
}

/** The newest first. */
export async function listKeys(person: Person): Promise<AiStatus["keys"]> {
  const { rows } = await db().query<{
    provider: AiKeyProvider;
    last_four: string;
    problem: string | null;
    added_at: Date;
  }>("SELECT provider, last_four, problem, added_at FROM ai_keys WHERE person_id = $1 ORDER BY added_at DESC", [
    person.id,
  ]);
  return rows.map(({ provider, last_four, problem, added_at }) => ({
    provider,
    lastFour: last_four,
    addedAt: added_at.toISOString(),
    problem,
  }));
}

export async function openKey(person: Person, provider: AiKeyProvider): Promise<string> {
  const { rows } = await db().query<{ key: Buffer }>("SELECT key FROM ai_keys WHERE person_id = $1 AND provider = $2", [
    person.id,
    provider,
  ]);
  try {
    if (rows[0]) return open(KEY, person.id, rows[0].key).toString();
  } catch {
    // Sealed with an earlier AIHAWK_SECRET.
  }
  throw new AiTrouble(`Your ${nameOf(provider)} key is gone. Add one and try again.`, "answer");
}

/** What the person has to mend at the provider, or null once the key worked. */
export async function noteProblem(person: Person, provider: AiKeyProvider, problem: string | null): Promise<void> {
  await db().query(
    `UPDATE ai_keys SET problem = $3
     WHERE person_id = $1 AND provider = $2 AND problem IS DISTINCT FROM $3`,
    [person.id, provider, problem],
  );
}
