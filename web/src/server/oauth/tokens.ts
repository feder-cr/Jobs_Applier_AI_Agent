// A code becomes a token for /mcp, and later a refresh token becomes the next one. None is stored as it is sent.
import type { PoolClient } from "pg";
import { hashSecret, randomSecret, sameSecret } from "../crypto";
import { db, transaction } from "../db";
import { createKey, type Person } from "../keys";
import { log } from "../log";
import { isOurs } from "./authorize";
import { OAuthError } from "./error";
import { mcpUrl, SCOPE } from "./metadata";

const ACCESS_SECONDS = 60 * 60;
const REFRESH_SECONDS = 90 * 24 * 60 * 60;

/** The person who let this app in, or null when the token is unknown, over or signed out. */
export async function findAgent(token: string): Promise<Person | null> {
  const { rows } = await db().query<Person>(
    `WITH used AS (
       UPDATE device_keys SET last_used_at = now() FROM oauth_tokens
       WHERE oauth_tokens.hash = $1 AND id = key_id AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
     )
     SELECT people.id, people.email, device_keys.id AS "keyId"
     FROM oauth_tokens JOIN device_keys ON device_keys.id = key_id JOIN people ON people.id = person_id
     WHERE oauth_tokens.hash = $1 AND kind = 'access' AND expires_at > now()`,
    [hashSecret(token)],
  );
  return rows[0] ?? null;
}

export async function exchange(form: URLSearchParams) {
  const one = (name: string) => {
    const [value, ...more] = form.getAll(name);
    if (more.length > 0) throw new OAuthError("invalid_request", `${name} came more than once.`);
    return value ?? "";
  };
  const clientId = one("client_id");
  if (!clientId) throw new OAuthError("invalid_request", "client_id is missing.");
  if (!form.getAll("resource").every(isOurs)) {
    throw new OAuthError("invalid_target", `The only resource here is ${mcpUrl()}.`);
  }
  const type = one("grant_type");
  if (type === "refresh_token") return refresh(one("refresh_token"), clientId);
  if (type !== "authorization_code") {
    throw new OAuthError("unsupported_grant_type", "Only authorization_code and refresh_token are known.");
  }
  return redeem(one("code"), clientId, form.has("redirect_uri") ? one("redirect_uri") : null, one("code_verifier"));
}

async function redeem(code: string, clientId: string, redirectUri: string | null, verifier: string) {
  // Gone with the first try, whatever comes of it.
  const { rows } = await db().query<{
    person_id: string;
    client_id: string;
    client_name: string;
    redirect_uri: string;
    code_challenge: string;
    in_time: boolean;
  }>("DELETE FROM oauth_codes WHERE hash = $1 RETURNING *, expires_at > now() AS in_time", [hashSecret(code)]);
  const [asked] = rows;
  const itsOwn =
    asked?.in_time &&
    asked.client_id === clientId &&
    // OAuth 2.1 leaves the address out here. An app that still sends it has to send the same one.
    (redirectUri === null || asked.redirect_uri === redirectUri) &&
    sameSecret(hashSecret(verifier).toString("base64url"), asked.code_challenge);
  if (!itsOwn) throw new OAuthError("invalid_grant", "This code is not valid. It works once, within a minute.");
  return transaction(async (on) => {
    const { keyId } = await createKey(asked.person_id, `${asked.client_name} (MCP)`, "agent", on);
    return issue(on, keyId, clientId);
  });
}

async function refresh(token: string, clientId: string) {
  const issued = await transaction(async (on) => {
    const { rows } = await on.query<{ key_id: string; used_before: boolean }>(
      // The same token again within a minute is an app that asks for two things at once, or did not get our answer.
      // The key is locked, and before any token, because that is also the order in which signing the app out goes.
      `SELECT key_id, coalesce(used_at < now() - interval '1 minute', false) AS used_before
       FROM oauth_tokens JOIN device_keys ON device_keys.id = key_id
       WHERE oauth_tokens.hash = $1 AND kind = 'refresh' AND client_id = $2 AND expires_at > now()
       FOR UPDATE OF device_keys`,
      [hashSecret(token), clientId],
    );
    const [known] = rows;
    if (!known) return null;
    if (known.used_before) {
      // Two have this token, and only one of them can be the app. Both are signed out.
      await on.query("DELETE FROM device_keys WHERE id = $1", [known.key_id]);
      log("refresh_token_used_twice", { key: known.key_id });
      return null;
    }
    await on.query("UPDATE oauth_tokens SET used_at = coalesce(used_at, now()) WHERE hash = $1", [hashSecret(token)]);
    return issue(on, known.key_id, clientId);
  });
  if (!issued) throw new OAuthError("invalid_grant", "This sign-in has ended. Connect again.");
  return issued;
}

async function issue(on: PoolClient, keyId: string, clientId: string) {
  const make = async (kind: "access" | "refresh", seconds: number) => {
    const token = `aho_${kind}_${randomSecret()}`;
    await on.query(
      `INSERT INTO oauth_tokens (hash, key_id, kind, client_id, expires_at)
       VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5))`,
      [hashSecret(token), keyId, kind, clientId, seconds],
    );
    return token;
  };
  return {
    access_token: await make("access", ACCESS_SECONDS),
    token_type: "Bearer",
    expires_in: ACCESS_SECONDS,
    refresh_token: await make("refresh", REFRESH_SECONDS),
    scope: `${SCOPE} offline_access`,
  };
}

/** For the schedule: what is over leaves nothing behind, and an app that cannot come back leaves the list of devices. */
export async function sweepAgents(): Promise<void> {
  await db().query("DELETE FROM oauth_codes WHERE expires_at < now()");
  await db().query("DELETE FROM oauth_tokens WHERE expires_at < now() OR used_at < now() - interval '30 days'");
  await db().query(
    `DELETE FROM device_keys WHERE scope = 'agent'
       AND NOT EXISTS (SELECT 1 FROM oauth_tokens WHERE key_id = device_keys.id)`,
  );
}
