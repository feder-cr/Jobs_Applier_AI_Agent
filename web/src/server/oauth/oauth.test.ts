import { beforeAll, expect, spyOn, test } from "bun:test";
import { createHash } from "node:crypto";
import { NextRequest } from "next/server";
import { GET as authorizationServerRoute } from "../../app/.well-known/oauth-authorization-server/route";
import { GET as resourceRoute } from "../../app/.well-known/oauth-protected-resource/mcp/route";
import { POST as decisionRoute } from "../../app/oauth/decision/route";
import { POST as registerRoute } from "../../app/oauth/register/route";
import { OPTIONS, POST as tokenRoute } from "../../app/oauth/token/route";
import { db, transaction } from "../db";
import { findKey } from "../keys";
import { type SignedInPerson, signedInPerson, testServer } from "../testing";
import { type Asked, readRequest } from "./authorize";
import { readClient } from "./clients";
import * as documents from "./document";
import { findAgent, sweepAgents } from "./tokens";

testServer();

const SITE = "https://aihawk.example.com";
const CALLBACK = "https://app.example.com/callback";
const VERIFIER = "a-verifier-of-at-least-forty-three-characters-x";
const CHALLENGE = createHash("sha256").update(VERIFIER).digest("base64url");

let jane: SignedInPerson;
let clientId: string;
beforeAll(async () => {
  jane = await signedInPerson();
  clientId = (await register({ client_name: "Some App", redirect_uris: [CALLBACK] })).client_id;
});

async function register(body: unknown) {
  const response = await registerRoute(post("/oauth/register", JSON.stringify(body)));
  return { status: response.status, ...(await response.json()) };
}

const post = (path: string, body: string, headers: Record<string, string> = {}) =>
  new Request(`${SITE}${path}`, { method: "POST", body, headers });

const request = (changes: Record<string, string | null> = {}) => {
  const query = new URLSearchParams();
  const fields = {
    response_type: "code",
    client_id: clientId,
    redirect_uri: CALLBACK,
    code_challenge: CHALLENGE,
    code_challenge_method: "S256",
    state: "its state",
    resource: `${SITE}/mcp`,
    scope: "jobs:prepare offline_access",
    ...changes,
  };
  for (const [name, value] of Object.entries(fields)) if (value !== null) query.set(name, value);
  return query;
};

/** Presses a button on the consent page, and returns where the browser goes next. */
async function decide(answer: "allow" | "deny", query = request(), { apiKey = jane.apiKey, origin = SITE } = {}) {
  const response = await decisionRoute(
    new NextRequest(`${SITE}/oauth/decision`, {
      method: "POST",
      body: new URLSearchParams({ request: query.toString(), answer }).toString(),
      headers: { origin, host: new URL(SITE).host, cookie: `__Host-aihawk=${apiKey}` },
    }),
  );
  return { status: response.status, to: response.headers.get("location") ?? "" };
}

async function codeFor(query = request()): Promise<string> {
  const { to } = await decide("allow", query);
  return new URL(to).searchParams.get("code") ?? "";
}

async function token(fields: Record<string, string | undefined>) {
  const response = await tokenRoute(
    post("/oauth/token", new URLSearchParams(fields as Record<string, string>).toString()),
  );
  expect(response.headers.get("cache-control")).toBe("no-store");
  return { status: response.status, ...(await response.json()) };
}

const redeem = (code: string, changes: Record<string, string | undefined> = {}) =>
  token({
    grant_type: "authorization_code",
    client_id: clientId,
    redirect_uri: CALLBACK,
    code_verifier: VERIFIER,
    resource: `${SITE}/mcp`,
    code,
    ...changes,
  });
const refresh = (refresh_token: string, changes: Record<string, string> = {}) =>
  token({ grant_type: "refresh_token", client_id: clientId, refresh_token, ...changes });

test("the metadata says what Claude, ChatGPT and Codex look for", async () => {
  const resource = await resourceRoute(new Request(SITE));
  expect(await resource.json()).toMatchObject({ resource: `${SITE}/mcp`, authorization_servers: [SITE] });
  expect(resource.headers.get("access-control-allow-origin")).toBe("*");
  expect(await (await authorizationServerRoute(new Request(SITE))).json()).toMatchObject({
    issuer: SITE,
    authorization_endpoint: `${SITE}/oauth/authorize`,
    token_endpoint: `${SITE}/oauth/token`,
    registration_endpoint: `${SITE}/oauth/register`,
    scopes_supported: expect.arrayContaining(["offline_access"]),
    token_endpoint_auth_methods_supported: ["none"],
    code_challenge_methods_supported: ["S256"],
    client_id_metadata_document_supported: true,
    authorization_response_iss_parameter_supported: true,
  });
  expect(OPTIONS().headers.get("access-control-allow-headers")).toContain("Authorization");
});

test("a yes gives a code, and the code a token for the tools and nothing else", async () => {
  const { status, to } = await decide("allow");
  const answer = new URL(to);
  expect(status).toBe(303);
  expect(answer.origin + answer.pathname).toBe(CALLBACK);
  expect(Object.fromEntries(answer.searchParams)).toEqual({
    code: expect.any(String),
    state: "its state",
    iss: SITE,
  });

  const granted = await redeem(answer.searchParams.get("code") ?? "");
  expect(granted).toMatchObject({ status: 200, token_type: "Bearer", expires_in: 3600 });
  expect((await findAgent(granted.access_token))?.id).toBe(jane.person.id);
  expect(await findKey(granted.access_token, "person")).toBeNull();
  const line = (await jane.api.keys()).find(({ device }) => device === "Some App (MCP)");
  await jane.api.revokeKey(line?.keyId ?? "");
  expect(await findAgent(granted.access_token)).toBeNull();
  expect(await refresh(granted.refresh_token)).toMatchObject({ status: 400, error: "invalid_grant" });
});

test("nothing that opens a door is stored as it is", async () => {
  const code = await codeFor();
  const { rows } = await db().query("SELECT * FROM oauth_codes");
  expect(JSON.stringify(rows)).not.toContain(code);
  const { access_token, refresh_token } = await redeem(code);
  const { rows: kept } = await db().query("SELECT device_keys::text, t::text FROM device_keys, oauth_tokens t");
  expect(JSON.stringify(kept)).not.toContain(access_token);
  expect(JSON.stringify(kept)).not.toContain(refresh_token);
});

test("a no tells the app so, and nothing is made", async () => {
  const answer = new URL((await decide("deny")).to);
  expect(Object.fromEntries(answer.searchParams)).toMatchObject({
    error: "access_denied",
    state: "its state",
    iss: SITE,
  });
  expect(answer.searchParams.has("code")).toBe(false);
});

test("a decision counts only from our own page and from someone signed in", async () => {
  expect(await decide("allow", request(), { origin: "https://evil.example.com" })).toEqual({ status: 403, to: "" });
  const { to } = await decide("allow", request(), { apiKey: "" });
  expect(to).toStartWith("/oauth/authorize?response_type=code");
  // A key that opens only the tools cannot let another app in.
  const { access_token } = await redeem(await codeFor());
  expect((await decide("allow", request(), { apiKey: access_token })).to).toStartWith("/oauth/authorize?");
});

test("a decision counts as a request, so that nobody can send the server to other sites without end", async () => {
  const someone = await signedInPerson("jane.often@example.com");
  const read = spyOn(documents, "readDocument").mockRejectedValue(new Error("Not there."));
  const query = request({ client_id: "https://app.example.com/client.json" });
  await decide("allow", query, { apiKey: someone.apiKey });
  expect(read).toHaveBeenCalledTimes(1);
  await db().query("UPDATE rate_limits SET count = 300 WHERE key = $1", [`person:${someone.person.id}`]);
  const { to } = await decide("allow", query, { apiKey: someone.apiKey });
  expect(to).toStartWith("/oauth/authorize?");
  expect(read).toHaveBeenCalledTimes(1);
  read.mockRestore();
});

test("an address the app did not give before is never answered to", async () => {
  for (const redirect_uri of [
    "https://evil.example.com/callback",
    `${CALLBACK}/`,
    `${CALLBACK}?more=1`,
    "http://app.example.com/callback",
    "https://app.example.com:8443/callback",
    "http://localhost/callback",
    "javascript:alert(1)",
  ]) {
    await expect(readRequest(request({ redirect_uri }))).rejects.toMatchObject({ code: "invalid_redirect_uri" });
    expect((await decide("allow", request({ redirect_uri }))).to).toStartWith("/oauth/authorize?");
  }
  await expect(readRequest(request({ redirect_uri: null }))).rejects.toMatchObject({ code: "invalid_request" });
  await expect(readRequest(request({ client_id: "made-up" }))).rejects.toMatchObject({ code: "invalid_client" });
  const twice = request();
  twice.append("redirect_uri", CALLBACK);
  await expect(readRequest(twice)).rejects.toMatchObject({ code: "invalid_request" });
  await expect(readRequest(request({ state: "x".repeat(4000) }))).rejects.toMatchObject({ code: "invalid_request" });
});

test("what else is wrong with a request is told to the app", async () => {
  const refused = async (changes: Record<string, string | null>) => {
    const read = await readRequest(request(changes));
    const { searchParams } = new URL("refused" in read ? read.refused : SITE);
    expect(searchParams.get("iss")).toBe(SITE);
    expect(searchParams.get("state")).toBe("its state");
    return searchParams.get("error");
  };
  expect(await refused({ response_type: "token" })).toBe("unsupported_response_type");
  expect(await refused({ code_challenge: null })).toBe("invalid_request");
  expect(await refused({ code_challenge_method: "plain" })).toBe("invalid_request");
  expect(await refused({ code_challenge_method: null })).toBe("invalid_request");
  expect(await refused({ resource: "https://other.example.com/mcp" })).toBe("invalid_target");
  expect("client" in (await readRequest(request({ resource: null, state: null })))).toBe(true);
});

test("on the person's own computer the port may be another one, and nothing else may", async () => {
  const { client_id } = await register({ redirect_uris: ["http://localhost/callback", "http://127.0.0.1:1/callback"] });
  const reads = (redirect_uri: string) => readRequest(request({ client_id, redirect_uri }));
  for (const good of ["http://localhost:3118/callback", "http://127.0.0.1:50123/callback"]) {
    expect(((await reads(good)) as Asked).redirectUri).toBe(good);
  }
  for (const bad of [
    "http://localhost:3118/other",
    "http://localhost.example.com:3118/callback",
    "https://localhost/callback",
  ]) {
    await expect(reads(bad)).rejects.toMatchObject({ code: "invalid_redirect_uri" });
  }
});

test("registration keeps the addresses it can answer to, and refuses when there are none", async () => {
  const mixed = await register({ client_name: "  An\u202eeditor ", redirect_uris: ["editor://callback", CALLBACK] });
  expect(mixed).toMatchObject({
    status: 201,
    client_name: "Aneditor",
    redirect_uris: [CALLBACK],
    token_endpoint_auth_method: "none",
  });
  for (const redirect_uris of [
    ["javascript:alert(1)"],
    ["http://app.example.com/"],
    [`${CALLBACK}#x`],
    [],
    undefined,
  ]) {
    expect(await register({ redirect_uris })).toMatchObject({ status: 400, error: "invalid_redirect_uri" });
  }
  const broken = await registerRoute(post("/oauth/register", "not json"));
  expect(await broken.json()).toMatchObject({ error: "invalid_client_metadata" });
  expect((await registerRoute(post("/oauth/register", "x".repeat(20_000)))).status).toBe(413);
});

test("an app can name itself with a document it publishes", async () => {
  const id = "https://app.example.com/client.json";
  const published = { client_id: id, client_name: "Published App", redirect_uris: [CALLBACK] };
  const reads = (document: unknown) => readClient(id, async () => document);
  expect(await reads(published)).toEqual({
    id,
    name: "Published App",
    redirectUris: [CALLBACK],
    site: "app.example.com",
  });
  // ChatGPT likes a signed way best and knows ours too.
  const several = { token_endpoint_auth_methods_supported: ["none", "private_key_jwt"] };
  expect(await reads({ ...published, ...several, token_endpoint_auth_method: "private_key_jwt" })).toMatchObject({
    id,
  });
  for (const wrong of [
    { ...published, client_id: "https://app.example.com/other.json" },
    { ...published, redirect_uris: undefined },
    { ...published, token_endpoint_auth_method: "private_key_jwt" },
    "a string",
    null,
  ]) {
    await expect(reads(wrong)).rejects.toMatchObject({ code: "invalid_client" });
  }
  const read = spyOn(documents, "readDocument");
  await expect(readClient("https://10.0.0.1/client.json", read)).rejects.toMatchObject({ code: "invalid_client" });
  await expect(readClient("http://app.example.com/client.json", read)).rejects.toMatchObject({
    code: "invalid_client",
  });
  expect(read).not.toHaveBeenCalled();
  read.mockRestore();
});

test("a code works once, within a minute, for the app and the address it was made for", async () => {
  const code = await codeFor();
  expect((await redeem(code)).status).toBe(200);
  expect(await redeem(code)).toMatchObject({ status: 400, error: "invalid_grant" });

  const late = await codeFor();
  await db().query("UPDATE oauth_codes SET expires_at = expires_at - interval '61 seconds'");
  expect(await redeem(late)).toMatchObject({ error: "invalid_grant" });

  const other = await register({ client_name: "Another", redirect_uris: [CALLBACK] });
  for (const wrong of [
    { client_id: other.client_id },
    { redirect_uri: "https://app.example.com/other" },
    { code_verifier: "not-the-verifier-that-was-promised-at-the-start" },
    { code_verifier: "" },
  ]) {
    const once = await codeFor();
    expect(await redeem(once, wrong)).toMatchObject({ status: 400, error: "invalid_grant" });
    expect(await redeem(once)).toMatchObject({ error: "invalid_grant" }); // the wrong try used it up
  }
  expect(await redeem(await codeFor(), { resource: "https://other.example.com" })).toMatchObject({
    error: "invalid_target",
  });
  expect(await redeem("made-up")).toMatchObject({ error: "invalid_grant" });
  expect(await token({ grant_type: "client_credentials", client_id: clientId })).toMatchObject({
    error: "unsupported_grant_type",
  });
  expect(await token({ grant_type: "authorization_code" })).toMatchObject({ error: "invalid_request" });
});

test("a token ends after an hour, and a refresh token brings the next one", async () => {
  const first = await redeem(await codeFor());
  const { keyId } = (await findAgent(first.access_token)) ?? {};
  await db().query("UPDATE oauth_tokens SET expires_at = now() WHERE key_id = $1 AND kind = 'access'", [keyId]);
  expect(await findAgent(first.access_token)).toBeNull();

  const second = await refresh(first.refresh_token);
  expect(second.status).toBe(200);
  expect(second.refresh_token).not.toBe(first.refresh_token);
  expect((await findAgent(second.access_token))?.keyId).toBe(keyId); // still the same line on the account page

  // The app asked twice at once, or the answer got lost on the way. Whichever it keeps has to work.
  const again = await refresh(first.refresh_token);
  expect(again.status).toBe(200);
  expect(await findAgent(second.access_token)).not.toBeNull();
  expect(await findAgent(again.access_token)).not.toBeNull();
  expect(await findAgent(again.refresh_token)).toBeNull();

  expect(await refresh(again.refresh_token, { client_id: "another" })).toMatchObject({ error: "invalid_grant" });
  expect(await refresh("made-up")).toMatchObject({ error: "invalid_grant" });
});

test("a refresh token used a second time later signs the app out", async () => {
  const first = await redeem(await codeFor());
  const second = await refresh(first.refresh_token);
  await db().query("UPDATE oauth_tokens SET used_at = used_at - interval '61 seconds'");
  expect(await refresh(first.refresh_token)).toMatchObject({ status: 400, error: "invalid_grant" });
  expect(await findAgent(second.access_token)).toBeNull();
  expect(await refresh(second.refresh_token)).toMatchObject({ error: "invalid_grant" });
});

test("an app that comes back while it is being signed out hears that it is over", async () => {
  const { access_token, refresh_token } = await redeem(await codeFor());
  const { keyId } = (await findAgent(access_token)) ?? {};
  const answer = await transaction(async (on) => {
    // What deleting a key does, taken apart: first the key is locked, then its tokens go.
    await on.query("SELECT 1 FROM device_keys WHERE id = $1 FOR UPDATE", [keyId]);
    const answer = refresh(refresh_token);
    await Bun.sleep(100);
    await on.query("DELETE FROM device_keys WHERE id = $1", [keyId]);
    return { answer };
  });
  expect(await answer.answer).toMatchObject({ status: 400, error: "invalid_grant" });
});

test("the schedule clears away what is over and keeps what is not", async () => {
  const over = await redeem(await codeFor());
  const { keyId } = (await findAgent(over.access_token)) ?? {};
  await db().query("UPDATE oauth_tokens SET expires_at = now() - interval '1 second' WHERE key_id = $1", [keyId]);
  await codeFor();
  await db().query("UPDATE oauth_codes SET expires_at = now() - interval '1 second'");
  const alive = await redeem(await codeFor());
  await sweepAgents();
  expect((await db().query("SELECT 1 FROM oauth_codes")).rowCount).toBe(0);
  expect((await jane.api.keys()).some((key) => key.keyId === keyId)).toBe(false);
  expect(await findAgent(alive.access_token)).not.toBeNull();
  expect(await findKey(jane.apiKey, "person")).not.toBeNull();
});
