import { expect, test } from "bun:test";
import { PUT as putKey } from "../../app/api/v1/ai/keys/route";
import type { AiKeyProvider } from "../../contract/schema";
import { db } from "../db";
import { signedInPerson, testServer } from "../testing";
import { beginOpenRouter, finishOpenRouter } from "./openrouter";
import { fakeAi, KEYS } from "./testing";

testServer();
const ai = fakeAi();

test("a key is tried where it belongs, kept sealed and shown by its last four", async () => {
  const { api, person } = await signedInPerson("jane.keys@example.com");
  expect(await api.ai.status()).toEqual({ active: null, keys: [], computers: [], chatgptPlanOffered: false });
  for (const provider of Object.keys(KEYS) as AiKeyProvider[]) await api.ai.setKey({ provider, key: KEYS[provider] });
  expect(ai.asked.map(({ provider, path }) => `${provider} ${path}`)).toEqual([
    "anthropic /v1/models",
    "openai /v1/models",
    "openrouter /api/v1/key",
    "orcarouter /v1/models",
  ]);
  const status = await api.ai.status();
  expect(status.active).toBe("orcarouter"); // the newest
  expect(status.keys.map(({ lastFour, problem }) => [lastFour, problem])).toEqual([
    ["DDDD", null],
    ["CCCC", null],
    ["BBBB", null],
    ["AAAA", null],
  ]);
  const { rows } = await db().query<{ key: Buffer }>("SELECT key FROM ai_keys WHERE person_id = $1", [person.id]);
  for (const { key } of rows) expect(key.toString("latin1")).not.toContain("invented");
  expect((await api.ai.deleteKey("orcarouter")).active).toBe("openrouter");
  await api.deleteData();
  expect((await api.ai.status()).keys).toEqual([]);
});

test("a sign-in is no key, and is sent nowhere", async () => {
  const { api, apiKey } = await signedInPerson("jane.signin@example.com");
  for (const key of [
    "sk-ant-oat01-invented",
    "sk-ant-sid01-invented",
    '{"claudeAiOauth":{"accessToken":"x"}}',
    "eyJhbGciOiJSUzI1NiJ9.eyJpbnZlbnRlZCI6dHJ1ZX0.x",
    '{"tokens":{"access_token":"x","refresh_token":"y"}}',
    "two words",
  ]) {
    await expect(api.ai.setKey({ provider: "anthropic", key })).rejects.toMatchObject({
      status: 422,
      code: "not_a_key",
    });
  }
  // A whole one is longer than any key, and is refused in the same words.
  const request = new Request("https://aihawk.example.com/api/v1/ai/keys", {
    method: "PUT",
    headers: { Authorization: `Bearer ${apiKey}` },
    body: JSON.stringify({ provider: "openai", key: `eyJ${"x".repeat(2000)}` }),
  });
  const answer = await putKey(request, { params: Promise.resolve({}) });
  expect(answer.status).toBe(422);
  expect((await answer.json()).code).toBe("not_a_key");
  expect(ai.asked).toEqual([]);
});

test("a key that does not work, or belongs elsewhere, is not kept", async () => {
  const { api } = await signedInPerson("jane.refused@example.com");
  const refused = { status: 422, code: "key_refused" };
  await expect(api.ai.setKey({ provider: "openai", key: "sk-proj-wrong" })).rejects.toMatchObject({
    ...refused,
    message: "OpenAI does not take this key. Make a new one there and add it.",
  });
  expect(ai.asked).toHaveLength(1);
  // It never leaves for the wrong company.
  await expect(api.ai.setKey({ provider: "openai", key: KEYS.anthropic })).rejects.toMatchObject(refused);
  await expect(api.ai.setKey({ provider: "orcarouter", key: KEYS.openrouter })).rejects.toMatchObject(refused);
  expect(ai.asked).toHaveLength(1);
  expect((await api.ai.status()).keys).toEqual([]);
});

test("OpenRouter's button brings a key, only to the browser that pressed it", async () => {
  const jane = await signedInPerson("jane.button@example.com");
  const john = await signedInPerson("john.button@example.com");
  const { url, kept } = beginOpenRouter(jane.person);
  const query = Object.fromEntries(new URL(url).searchParams);
  expect(query).toMatchObject({
    callback_url: "https://aihawk.example.com/ai/openrouter/callback",
    code_challenge_method: "S256",
    key_label: "AIHawk",
    limit: "5",
  });
  const back = { state: query.state ?? "", code: "invented-code" };
  expect(await finishOpenRouter(jane.person, kept, { ...back, code: null })).toBe("cancelled");
  expect(await finishOpenRouter(jane.person, kept, { ...back, state: "another" })).toBe("failed");
  expect(await finishOpenRouter(jane.person, undefined, back)).toBe("failed");
  expect(await finishOpenRouter(john.person, kept, back)).toBe("failed");
  expect(ai.asked).toEqual([]);
  expect(await finishOpenRouter(jane.person, kept, back)).toBe("connected");
  const { code, code_verifier } = ai.asked[0]?.body ?? {};
  expect(code).toBe("invented-code");
  expect(new Bun.CryptoHasher("sha256").update(code_verifier).digest("base64url")).toBe(query.code_challenge ?? "");
  expect(url).not.toContain(code_verifier);
  expect(await jane.api.ai.status()).toMatchObject({ active: "openrouter", keys: [{ lastFour: "CCCC" }] });
});
