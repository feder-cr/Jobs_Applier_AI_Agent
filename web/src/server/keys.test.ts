import { expect, test } from "bun:test";
import { publicApi } from "./api";
import { db } from "./db";
import { createKey, findKey, sweepKeys } from "./keys";
import { signedInPerson, testServer } from "./testing";

testServer();

test("a key opens the account it was made for, and is stored as a hash", async () => {
  const jane = await signedInPerson();
  await signedInPerson("john.roe@example.com");
  const api = await publicApi.signedIn(jane.apiKey);
  expect(api?.email).toBe("jane.doe@example.com");
  expect(api?.keyId).toBe(jane.person.keyId);
  const { rows } = await db().query("SELECT device_keys::text AS row FROM device_keys");
  expect(rows).toHaveLength(2);
  expect(JSON.stringify(rows)).not.toContain(jane.apiKey.slice(4, 20));
});

test("anything else opens nothing", async () => {
  const { apiKey } = await signedInPerson();
  for (const wrong of ["", "ahk_", apiKey.slice(0, -1), `${apiKey}x`, apiKey.toUpperCase(), `sk_${apiKey}`]) {
    expect(await publicApi.signedIn(wrong)).toBeNull();
  }
});

test("a linked computer's key opens only what is for computers", async () => {
  const { person, apiKey } = await signedInPerson();
  const computer = await createKey(person.id, "AIHawk link", "computer");
  expect(await publicApi.signedIn(computer.apiKey)).toBeNull();
  expect((await findKey(computer.apiKey, "computer"))?.id).toBe(person.id);
  expect(await findKey(apiKey, "computer")).toBeNull();
});

test("keys are listed newest first, with this one marked and when each was used", async () => {
  const { api, person } = await signedInPerson();
  const added = await createKey(person.id, "AIHawk terminal on laptop", "person");
  const keys = await api.keys();
  expect(keys.map(({ device, current }) => [device, current])).toEqual([
    ["AIHawk terminal on laptop", false],
    ["A test", true],
  ]);
  expect(keys[0]).toMatchObject({ keyId: added.keyId, lastUsedAt: null });
  expect(keys[1]?.keyId).toBe(person.keyId);
  expect(Date.now() - Date.parse(keys[1]?.lastUsedAt ?? "")).toBeLessThan(10_000);
});

test("when a key was used is written at most once a minute", async () => {
  const { api, apiKey, person } = await signedInPerson();
  const usedAt = async () => (await api.keys())[0]?.lastUsedAt;
  const age = (seconds: number) =>
    db().query("UPDATE device_keys SET last_used_at = now() - make_interval(secs => $2) WHERE id = $1", [
      person.keyId,
      seconds,
    ]);
  await age(50);
  const before = await usedAt();
  await publicApi.signedIn(apiKey);
  expect(await usedAt()).toBe(before);
  await age(70);
  await publicApi.signedIn(apiKey);
  expect(Date.now() - Date.parse((await usedAt()) ?? "")).toBeLessThan(10_000);
});

test("a revoked key is signed out at once, and nobody revokes someone else's", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.roe@example.com");
  const laptop = await createKey(jane.person.id, "Laptop", "person");
  for (const id of [laptop.keyId, "not-a-key"]) {
    await expect(john.api.revokeKey(id)).rejects.toMatchObject({ status: 404, code: "key_not_found" });
  }
  expect(await publicApi.signedIn(laptop.apiKey)).not.toBeNull();
  await jane.api.revokeKey(laptop.keyId);
  expect(await publicApi.signedIn(laptop.apiKey)).toBeNull();
  await jane.api.revokeKey("current");
  expect(await publicApi.signedIn(jane.apiKey)).toBeNull();
  expect(await publicApi.signedIn(john.apiKey)).not.toBeNull();
});

test("a key nobody used for 180 days is forgotten, and a linked computer is not", async () => {
  const jane = await signedInPerson();
  const old = await createKey(jane.person.id, "Old laptop", "person");
  await createKey(jane.person.id, "New laptop", "person");
  await createKey(jane.person.id, "AIHawk link", "computer");
  await db().query(
    `UPDATE device_keys SET created_at = now() - interval '181 days'
     WHERE person_id = $1 AND (id = $2 OR id = $3 OR scope = 'computer')`,
    [jane.person.id, old.keyId, jane.person.keyId],
  );
  await sweepKeys();
  const kept = (await jane.api.keys()).map(({ device }) => device);
  expect(kept).toHaveLength(3);
  expect(kept).not.toContain("Old laptop"); // the first one is as old, and was used just now
});
