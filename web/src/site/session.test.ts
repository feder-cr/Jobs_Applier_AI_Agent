import { afterAll, beforeEach, expect, mock, test } from "bun:test";
import { Glob } from "bun";
import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { publicApi } from "@/server/api";
import { ADA } from "./fake/resumes";

// Next's request, as far as a session looks at it.
let sent: Record<string, string> = {};
let jar = new Map<string, string>();
let written: { name: string; value: string | null; options: object }[] = [];
const real = { ...(await import("next/headers")) };
mock.module("next/headers", () => ({
  ...real,
  headers: async () => new Headers(sent),
  cookies: async () => ({
    get: (name: string) => (jar.has(name) ? { name, value: jar.get(name) } : undefined),
    set: (name: string, value: string, options: object) => {
      jar.set(name, value);
      written.push({ name, value, options });
    },
    delete: ({ name, ...options }: { name: string }) => {
      jar.delete(name);
      written.push({ name, value: null, options });
    },
  }),
}));

const { backend } = await import("./backend");
const { act, actAsPerson } = await import("./act");
const { person, requirePerson, SESSION_COOKIE, SESSION_OPTIONS } = await import("./session");
const { startSignIn, verifySignIn } = await import("./actions/sign-in");
const { deleteData, signOut } = await import("./actions/account");
const { DARK_COOKIE, isDark } = await import("./look");
const { POST: keepLook } = await import("@/app/data/look/route");
const { saveAiKey } = await import("./actions/ai");
const { dataFor } = await import("./data");
const { saveResume, sendWithApplications } = await import("./actions/resume");
const { POST: drawResume } = await import("@/app/data/resume/route");
const { default: PackDonePage } = await import("@/app/(app)/packs/done/page");

const FAKE = process.env.AIHAWK_FAKE;
const HERE = { host: "aihawk.example.com", origin: "https://aihawk.example.com" };
beforeEach(() => {
  process.env.AIHAWK_FAKE = "1";
  sent = { ...HERE };
  jar = new Map();
  written = [];
});
afterAll(() => {
  if (FAKE === undefined) delete process.env.AIHAWK_FAKE;
  else process.env.AIHAWK_FAKE = FAKE;
  mock.module("next/headers", () => real);
});

async function signIn(email = "ada@example.com") {
  const started = await startSignIn({ email });
  if (!started.ok) throw new Error(started.message);
  return verifySignIn({ signInId: started.value.signInId, code: "12345678" });
}

test("signing in keeps the key in a cookie no script and no other site can read, and tells the page nothing of it", async () => {
  const answer = await signIn("new.person@example.com");
  expect(answer).toEqual({ ok: true, value: { created: true } });
  expect(written).toEqual([{ name: "__Host-aihawk", value: expect.stringMatching(/^ahk_/), options: SESSION_OPTIONS }]);
  // What a browser asks of a __Host- cookie: secure, for the whole site, and no domain.
  expect(SESSION_OPTIONS).toMatchObject({ httpOnly: true, secure: true, sameSite: "lax", path: "/" });
  expect(SESSION_OPTIONS).not.toHaveProperty("domain");
  expect((await person())?.email).toBe("new.person@example.com");
});

test("a wrong code leaves no cookie and says how many tries are left", async () => {
  const started = await startSignIn({ email: "ada@example.com" });
  if (!started.ok) throw new Error(started.message);
  const answer = await verifySignIn({ signInId: started.value.signInId, code: "111111" });
  expect(answer).toMatchObject({ ok: false, code: "wrong_code", extra: { triesLeft: 4 } });
  expect(written).toEqual([]);
});

test("someone without a key, or with one that opens nothing, is sent to sign in and back", async () => {
  sent["x-aihawk-path"] = "/packs?x=1";
  for (const key of [undefined, "ahk_nothing"]) {
    if (key) jar.set(SESSION_COOKIE, key);
    expect(await person()).toBeNull();
    const gone = await requirePerson().then(
      () => "stayed",
      (error: { digest?: string }) => error.digest,
    );
    expect(gone).toContain("/sign-in?next=%2Fpacks%3Fx%3D1");
  }
});

test("signing out forgets the cookie, also when the server cannot be told", async () => {
  await signIn();
  const { fakeBackend } = await import("./fake");
  const me = await fakeBackend().signedIn(jar.get(SESSION_COOKIE) ?? "");
  if (!me) throw new Error("not signed in");
  const revoke = me.revokeKey;
  me.revokeKey = async () => {
    throw new ApiError(503, "unavailable", "Not now.");
  };
  expect(await signOut()).toMatchObject({ ok: false, code: "unavailable" });
  me.revokeKey = revoke;
  expect(jar.has(SESSION_COOKIE)).toBe(false);
});

test("AIHawk is light until someone who is signed in switches dark mode on, and again when they sign out", async () => {
  const setDark = async (body: object) =>
    (await keepLook(new Request("https://x.example", { method: "POST", body: JSON.stringify(body) }))).json();
  await signIn();
  expect(await isDark()).toBe(false);
  written = [];
  expect(await setDark({ on: true })).toMatchObject({ ok: true });
  expect(written).toEqual([
    { name: DARK_COOKIE, value: "1", options: { ...SESSION_OPTIONS, maxAge: 365 * 24 * 60 * 60 } },
  ]);
  expect(await isDark()).toBe(true);
  // The switch is in the app, so the pages anyone can open stay light.
  await signOut();
  expect(await isDark()).toBe(false);
  // This browser still knows it when they come back.
  await signIn();
  expect(await isDark()).toBe(true);
  // Signed out from another device: the key is still in this browser, and opens nothing.
  const key = jar.get(SESSION_COOKIE) ?? "";
  jar.set(SESSION_COOKIE, "ahk_nothing");
  expect(await isDark()).toBe(false);
  jar.set(SESSION_COOKIE, key);
  expect(await setDark({ on: "yes" })).toMatchObject({ ok: false, code: "invalid" });
  sent.origin = "https://evil.example";
  expect(await setDark({ on: false })).toMatchObject({ ok: false, code: "other_site" });
  expect(await isDark()).toBe(true);
  sent = { ...HERE };
  expect(await setDark({ on: false })).toMatchObject({ ok: true });
  expect(await isDark()).toBe(false);
  expect(jar.has(DARK_COOKIE)).toBe(false);
});

test("nothing in the site follows what the computer is set to", async () => {
  const root = `${import.meta.dir}/..`;
  const files = [...new Glob("**/*.{ts,tsx,css,svg}").scanSync(root)].filter((file) => !/\.test\.tsx?$/.test(file));
  expect(files).toContain("app/globals.css");
  const follows = await Promise.all(
    files.map(async (file) =>
      (await Bun.file(`${root}/${file}`).text()).includes("prefers-color-scheme") ? [file] : [],
    ),
  );
  expect(follows.flat()).toEqual([]);
});

test("nothing changes for a page of another site, for input that does not fit, or for someone signed out", async () => {
  let ran = 0;
  const change = (input: unknown) => actAsPerson(z.object({ n: z.number() }), input, async () => ++ran);
  await signIn();
  sent.origin = "https://evil.example";
  expect(await change({ n: 1 })).toMatchObject({ ok: false, code: "other_site" });
  sent = { ...HERE };
  expect(await change({ n: "1" })).toMatchObject({ ok: false, code: "invalid" });
  jar.clear();
  expect(await change({ n: 1 })).toMatchObject({ ok: false, code: "signed_out" });
  expect(ran).toBe(0);
  await signIn();
  expect(await change({ n: 1 })).toEqual({ ok: true, value: 1 });
});

test("a refusal comes back in its own words, anything else is thrown and logged by the server", async () => {
  const refuse = () => {
    throw new ApiError(422, "fix_answers", "Look again.", { problems: [1] });
  };
  expect(await act(z.null(), null, refuse)).toEqual({
    ok: false,
    code: "fix_answers",
    message: "Look again.",
    extra: { problems: [1] },
  });
  const broken = act(z.null(), null, async () => {
    throw new TypeError("a detail of ours");
  });
  expect(broken).rejects.toThrow(TypeError);
});

test("reading for our own pages says when nobody is signed in, and keeps details to itself", async () => {
  expect(await (await dataFor(async () => 1)).json()).toMatchObject({ ok: false, code: "signed_out" });
  await signIn();
  const answer = await dataFor(async (me) => me.email);
  expect(await answer.json()).toEqual({ ok: true, value: "ada@example.com" });
  expect(answer.headers.get("Cache-Control")).toBe("no-store");
  const failed = await dataFor(async () => {
    throw new Error("select * from people");
  });
  expect(await failed.text()).not.toContain("select");
});

test("a resume is drawn for its own page only, and a refusal says which characters no template has", async () => {
  const draw = async (name: string) => {
    const look = { template: "classic", paper: "a4", language: "en" };
    const document = { ...ADA, basics: { ...ADA.basics, name } };
    return drawResume(new Request("https://x.example", { method: "POST", body: JSON.stringify({ document, look }) }));
  };
  expect(await (await draw("Ada Rossi")).json()).toMatchObject({ code: "signed_out" });
  await signIn();
  const drawn = await draw("Ada Rossi");
  expect(drawn.headers.get("Cache-Control")).toBe("no-store");
  expect((await drawn.text()).slice(0, 5)).toBe("%PDF-");
  expect(await (await draw("Ada \u8cde")).json()).toMatchObject({
    code: "cannot_print",
    message: expect.stringContaining("\u8cde"),
  });
  expect(await (await draw("a".repeat(300_000))).json()).toMatchObject({ ok: false, code: "too_large" });
  sent.origin = "https://evil.example";
  expect(await (await draw("Ada Rossi")).json()).toMatchObject({ ok: false, code: "other_site" });
});

test("of two tabs, the one with the older resume neither saves nor sends it unasked", async () => {
  await signIn("two.tabs@example.com");
  const draft = { document: ADA, look: { template: "classic", paper: "a4", language: "en" } } as const;
  const first = await saveResume({ ...draft, replaces: null });
  if (!first.ok) throw new Error(first.message);
  expect(await saveResume({ ...draft, replaces: null })).toMatchObject({ ok: false, code: "draft_changed" });
  const older = { updatedAt: "2026-01-01T00:00:00.000Z" };
  expect(await sendWithApplications(older)).toMatchObject({ ok: false, code: "draft_changed" });
  expect(await sendWithApplications({ updatedAt: first.value })).toMatchObject({
    ok: true,
    value: { fileName: "Ada-Rossi.pdf" },
  });
});

test("a key for an AI goes in and never comes back, and what is no key is said in words", async () => {
  await signIn("new.person@example.com");
  const key = "sk-invented-key-of-hers-9aBc";
  const saved = await saveAiKey({ provider: "openai", key });
  expect(saved).toMatchObject({ ok: true, value: { active: "openai", keys: [{ lastFour: "9aBc" }] } });
  expect(JSON.stringify(saved)).not.toContain(key);
  for (const other of ["", "sk-ant-oat01-invented-sign-in", "x".repeat(5000)]) {
    const refused = await saveAiKey({ provider: "anthropic", key: other });
    expect(refused).toMatchObject({ ok: false, code: "not_a_key" });
  }
  sent.origin = "https://evil.example";
  expect(await saveAiKey({ provider: "openai", key })).toMatchObject({ ok: false, code: "other_site" });
});

test("the page after paying knows the purchase in its address", async () => {
  await signIn();
  const bought = await (await person())?.startPurchase({ applications: 100 });
  const shown = async (search: Record<string, string>) =>
    Bun.inspect(await PackDonePage({ params: Promise.resolve({}), searchParams: Promise.resolve(search) }), {
      depth: 9,
    });
  expect(await shown({ purchase: bought?.purchaseId ?? "" })).not.toContain("We do not know");
  expect(await shown({ purchase: "pur_other" })).toContain("We do not know");
});

test("data is deleted only when the words were typed", async () => {
  await signIn();
  expect(await deleteData({ typed: "yes" })).toMatchObject({ ok: false, code: "invalid" });
  expect((await (await person())?.applications({}))?.applications.length).toBeGreaterThan(0);
  expect(await deleteData({ typed: " Delete my data " })).toMatchObject({ ok: true });
  expect((await (await person())?.applications({}))?.applications).toEqual([]);
});

test("the invented backend is never part of a real site", async () => {
  const { NODE_ENV } = process.env;
  try {
    Object.assign(process.env, { NODE_ENV: "production" });
    expect(await backend()).toBe(publicApi);
    Object.assign(process.env, { NODE_ENV: "development", AIHAWK_FAKE: "" });
    expect(await backend()).toBe(publicApi);
  } finally {
    Object.assign(process.env, { NODE_ENV });
  }
});
