import { afterEach, beforeEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { POST as startRoute } from "../app/api/v1/sign-in/start/route";
import { POST as verifyRoute } from "../app/api/v1/sign-in/verify/route";
import { publicApi } from "./api";
import { db } from "./db";
import { findKey } from "./keys";
import { mailboxOf } from "./mailbox";
import { outbox, testServer, withKey } from "./testing";

testServer();
const box = outbox();

const out = spyOn(console, "log").mockImplementation(() => {});
beforeEach(async () => {
  box.sent.length = 0;
  box.mishaps.length = 0;
  await db().query("TRUNCATE people, sign_ins CASCADE");
  await db().query("TRUNCATE rate_limits");
});
afterEach(() => void out.mockClear());

const visitor = { ip: "203.0.113.7" };
const start = async (email = "jane.doe@example.com") => {
  const started = await publicApi.startSignIn(email, visitor);
  return { ...started, code: box.sent.at(-1)?.subject.slice(0, 8) ?? "" };
};
const verify = (signInId: string, code: string, device = "AIHawk website") =>
  publicApi.verifySignIn({ signInId, code, acceptTerms: true, device }, visitor);
async function signIn(email?: string, device?: string) {
  const { signInId, code } = await start(email);
  return verify(signInId, code, device);
}
/** Eight digits that are not these. */
const wrong = (code: string, by = 1) => String((Number(code) + by) % 100_000_000).padStart(8, "0");
const people = async () => (await db().query("SELECT * FROM people ORDER BY created_at")).rows;
const codeOf = (attempt: Promise<unknown>) =>
  attempt.then(
    () => "in",
    (error) => error.code as string,
  );

test("a code goes to the address, and typing it makes a person", async () => {
  const started = await start("Jane.Doe@example.com");
  expect(started).toMatchObject({ sentTo: "jane.doe@example.com", expiresInSeconds: 600 });
  expect(box.sent).toEqual([
    {
      to: "jane.doe@example.com",
      subject: `${started.code} is your AIHawk code`,
      text: `${started.code} is your code to sign in to AIHawk. It works for 10 minutes.

If you did not ask for it, ignore this email.`,
      key: expect.any(String),
    },
  ]);
  const { rows } = await db().query("SELECT code FROM sign_ins");
  expect(rows[0].code.toString("latin1")).not.toContain(started.code);
  const signedIn = await verify(started.signInId, ` ${started.code.slice(0, 3)} ${started.code.slice(3)}`);
  expect(signedIn).toMatchObject({ email: "jane.doe@example.com", created: true });
  const [person] = await people();
  expect(person).toMatchObject({ mailbox: "jane.doe@example.com", spent: 0, terms_version: "2026-12-24" });
  expect((await findKey(signedIn.apiKey, "person"))?.id).toBe(person.id);
  expect(JSON.stringify(out.mock.calls)).not.toContain("jane.doe");
});

test("coming back is the same person, and the first device stays signed in", async () => {
  const first = await signIn();
  const second = await signIn("jane.doe@example.com", "AIHawk terminal");
  expect(second.created).toBe(false);
  expect(await people()).toHaveLength(1);
  const me = await publicApi.signedIn(first.apiKey);
  expect((await me?.keys())?.map(({ device }) => device)).toEqual(["AIHawk terminal", "AIHawk website"]);
});

test("a code works once, also when it is typed many times at the same moment", async () => {
  await Promise.all(Array.from({ length: 5 }, () => db().query("SELECT pg_sleep(0.02)"))); // connections for all of them
  for (let round = 1; round <= 5; round++) {
    const { signInId, code } = await start();
    const all = await Promise.all(Array.from({ length: 5 }, () => codeOf(verify(signInId, code))));
    expect(all.sort()).toEqual([...Array(4).fill("code_expired"), "in"]);
    expect(await codeOf(verify(signInId, code))).toBe("code_expired");
    expect((await db().query("SELECT 1 FROM device_keys")).rowCount).toBe(round);
  }
});

test("guesses that come at once get five tries in all, and then not even the right code works", async () => {
  const { signInId, code } = await start();
  const guesses = Array.from({ length: 20 }, (_, at) => verify(signInId, wrong(code, at + 1)));
  const heard = await Promise.all(guesses.map((guess) => guess.catch((error) => error)));
  const counted = heard.filter((error) => error.code === "wrong_code").map((error) => error.extra.triesLeft);
  expect(counted.sort()).toEqual([1, 2, 3, 4]); // after the fifth there is nothing left to try
  expect(heard.filter((error) => error.code === "code_expired")).toHaveLength(16);
  expect((await db().query("SELECT tries FROM sign_ins")).rows).toEqual([{ tries: 5 }]);
  expect(await codeOf(verify(signInId, code))).toBe("code_expired");
});

test("a code is over after ten minutes, and opens only the sign-in it was sent for", async () => {
  const [one, other] = [await start(), await start("john.roe@example.com")];
  if (one.code !== other.code) expect(await codeOf(verify(one.signInId, other.code))).toBe("wrong_code");
  await db().query("UPDATE sign_ins SET expires_at = now() WHERE id = $1", [one.signInId]);
  expect(await codeOf(verify(one.signInId, one.code))).toBe("code_expired");
  for (const madeUp of ["made-up", randomUUID()]) expect(await codeOf(verify(madeUp, "12345678"))).toBe("code_expired");
});

test("one mailbox is one person, however it is written", async () => {
  expect(["J.Doe+x@gmail.com", "jdoe@googlemail.com", "j.doe+x@example.com"].map(mailboxOf)).toEqual([
    "jdoe@gmail.com",
    "jdoe@gmail.com",
    "j.doe+x@example.com",
  ]);
  await signIn("j.doe+x@gmail.com");
  expect(await signIn("jdoe@gmail.com")).toMatchObject({ created: false, email: "jdoe@gmail.com" });
  expect(await people()).toMatchObject([{ mailbox: "jdoe@gmail.com", email: "jdoe@gmail.com" }]);
});

test("an address that would reach a mailbox under another name is refused", async () => {
  const more = ["x<jdoe@gmail.com>", "jdoe@gmail.com,example.com", "jdoe@ｇmail.com", "jdoe", "jdoe@gmail.com."];
  for (const email of more) expect([email, await codeOf(start(email))]).toEqual([email, "invalid_email"]);
  expect(box.sent).toEqual([]);
});

test("+tag is another person only where it can be one", async () => {
  const one = ["outlook.com", "hotmail.co.uk", "live.fr", "icloud.com", "me.com", "proton.me", "fastmail.com"];
  for (const host of one) expect(mailboxOf(`Me+7@${host}`)).toBe(`me@${host}`);
  for (const host of ["example.com", "outlook.example.com", "notme.com"]) {
    expect(mailboxOf(`me+7@${host}`)).toBe(`me+7@${host}`);
  }
  await signIn("me+1@outlook.com");
  expect((await signIn("me+2@outlook.com")).created).toBe(false);
});

const from = (ip: string, email: string) => publicApi.startSignIn(email, { ip });

test("a stranger who asks for codes leaves some for the owner, and nobody gets more than ten an hour", async () => {
  // Another part of the same network is the same stranger.
  for (let count = 0; count < 5; count++) await from(`2001:db8:0:${count}::/64`, "jdoe@gmail.com");
  await expect(from("2001:db8:0:9::/64", "j.doe+x@gmail.com")).rejects.toMatchObject({
    status: 429,
    code: "too_many_codes",
    message: "Too many codes were sent to this email. Try again in 60 minutes.",
  });
  expect((await signIn("jdoe@gmail.com")).created).toBe(true);
  for (let count = 0; box.sent.length < 10; count++) await from(`203.0.113.${100 + count}`, "jdoe@gmail.com");
  expect(await codeOf(from("203.0.113.200", "jdoe@gmail.com"))).toBe("too_many_codes");
  await from("203.0.113.200", "john.roe@example.com");
});

test("one visitor can ask for 20 codes an hour, and bring ten new people a day", async () => {
  for (let count = 0; count < 10; count++) await signIn(`p${count}@gmail.com`);
  const { signInId, code } = await start("p10@gmail.com");
  expect(await codeOf(verify(signInId, code))).toBe("sign_up_limit");
  expect((await signIn("p0@gmail.com")).created).toBe(false);
  for (let count = 0; count < 8; count++) await start(`q${count}@gmail.com`);
  expect(await codeOf(start("q8@gmail.com"))).toBe("rate_limited");
  await from("203.0.113.8", "q8@gmail.com");
  expect(await people()).toHaveLength(10);
});

/** Someone new from there: "in", or why not. */
const arrive = async (ip: string, email: string) => {
  await db().query("DELETE FROM rate_limits WHERE key LIKE 'sign_in%'");
  const { signInId } = await from(ip, email);
  const code = box.sent.at(-1)?.subject.slice(0, 8) as string;
  return codeOf(publicApi.verifySignIn({ signInId, code, acceptTerms: true, device: "A test" }, { ip }));
};

test("one network brings 30 new people a day, however many addresses it has", async () => {
  for (let at = 0; at < 30; at++) expect(await arrive(`2001:db8:0:${at}::/64`, `p${at}@gmail.com`)).toBe("in");
  expect(await arrive("2001:db8:0:99::/64", "p30@gmail.com")).toBe("sign_up_limit");
  expect(await arrive("2001:db8:1:0::/64", "p30@gmail.com")).toBe("in");
});

test("one domain brings 20 new people a day, unless everyone has theirs there", async () => {
  for (let at = 0; at < 20; at++) expect(await arrive(`203.0.113.${at}`, `p${at}@example.com`)).toBe("in");
  expect(await arrive("203.0.113.30", "p20@example.com")).toBe("sign_up_limit");
  expect(await arrive("203.0.113.30", "p0@example.com")).toBe("in"); // here before
  for (let at = 0; at < 21; at++) expect(await arrive(`203.0.113.${at}`, `p${at}@yahoo.co.uk`)).toBe("in");
});

test("so many codes in an hour go out in all", async () => {
  await db().query("INSERT INTO rate_limits VALUES ('code_to_anyone:everyone', 999, now() + interval '20 minutes')");
  await start();
  await expect(start("john.roe@example.com")).rejects.toMatchObject({
    status: 429,
    message: "Too many people are signing in right now. Try again in 20 minutes.",
  });
});

test("a day has room for 500 new people, and for everyone who has been here before", async () => {
  await signIn();
  await db().query(
    "INSERT INTO people (email, mailbox, terms_version) SELECT n, n, 'test' FROM generate_series(1, 499) AS n",
  );
  const { signInId, code } = await start("john.roe@example.com");
  await expect(verify(signInId, code)).rejects.toMatchObject({
    status: 429,
    code: "sign_up_limit",
    message: "Too many people signed up today. Try again tomorrow.",
  });
  expect((await signIn()).created).toBe(false);
  await db().query("UPDATE people SET created_at = now() - interval '25 hours'");
  expect((await verify(signInId, code)).created).toBe(true);
});

test("deleting the data and signing in again gives no new free applications", async () => {
  await signIn();
  const [{ id }] = await people();
  await db().query("UPDATE people SET spent = 25");
  const { api } = await withKey(id);
  await api.deleteData();
  const again = await signIn("Jane.Doe@example.com");
  expect(again.created).toBe(false);
  const me = await publicApi.signedIn(again.apiKey);
  expect((await me?.account())?.applicationsLeft).toEqual({ free: 0, paid: 0, total: 0 });
});

test("an email that does not go out is tried once more, and then the person hears it", async () => {
  box.mishaps.push(500);
  await start();
  expect(box.sent).toHaveLength(1);
  box.mishaps.push(500, 502);
  await expect(start()).rejects.toMatchObject({ status: 503, code: "send_failed" });
  box.mishaps.push(422);
  await expect(start()).rejects.toMatchObject({ status: 503, code: "send_failed" });
  expect(box.sent).toHaveLength(1);
  // The email company takes only so many in a second.
  box.mishaps.push(429);
  await start();
  expect(box.sent).toHaveLength(2);
});

test("a code that was never sent is not counted", async () => {
  for (let time = 0; time < 12; time++) {
    box.mishaps.push(500, 500);
    expect(await codeOf(start())).toBe("send_failed");
  }
  for (let time = 0; time < 5; time++) await start();
  expect(await codeOf(start())).toBe("too_many_codes");
  expect(box.sent).toHaveLength(5);
});

test("without a key for email a site in production says no, and one at home prints the code", async () => {
  const { EMAIL_API_KEY, NODE_ENV } = process.env;
  delete process.env.EMAIL_API_KEY;
  try {
    await publicApi.startSignIn("jane.doe@example.com", visitor);
    expect(JSON.stringify(out.mock.calls)).toContain("is your AIHawk code");
    Object.assign(process.env, { NODE_ENV: "production" });
    out.mockClear();
    await expect(publicApi.startSignIn("jane.doe@example.com", visitor)).rejects.toMatchObject({ status: 503 });
    expect(JSON.stringify(out.mock.calls)).toContain("EMAIL_API_KEY");
    expect(JSON.stringify(out.mock.calls)).not.toContain("AIHawk code");
  } finally {
    Object.assign(process.env, { EMAIL_API_KEY, NODE_ENV });
  }
  expect(box.sent).toEqual([]);
});

test("over HTTP: 202 to start, and a sign-in without the terms says so", async () => {
  const post = (body: object) =>
    new Request("https://aihawk.example.com/api/v1/sign-in", { method: "POST", body: JSON.stringify(body) });
  const none = { params: Promise.resolve({}) };
  const started = await startRoute(post({ email: "jane.doe@example.com" }), none);
  expect(started.status).toBe(202);
  const { signInId } = await started.json();
  const input = { signInId, code: box.sent[0]?.subject.slice(0, 8), device: "AIHawk website" };
  const refused = await verifyRoute(post(input), none);
  expect([refused.status, (await refused.json()).code]).toEqual([400, "terms_not_accepted"]);
  const signedIn = await verifyRoute(post({ ...input, acceptTerms: true }), none);
  expect((await signedIn.json()).apiKey).toStartWith("ahk_");
  const nul = await verifyRoute(post({ ...input, signInId: "a\0b", acceptTerms: true }), none);
  expect([nul.status, (await nul.json()).code]).toEqual([400, "invalid_request"]);
  const noEmail = await startRoute(post({}), none);
  expect([noEmail.status, (await noEmail.json()).code]).toEqual([400, "invalid_email"]);
});
