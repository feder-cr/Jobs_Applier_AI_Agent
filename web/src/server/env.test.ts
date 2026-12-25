import { afterEach, beforeEach, expect, test } from "bun:test";
import { SITE_URL } from "../site/config";
import { env } from "./env";

const before = { ...process.env };
beforeEach(() => {
  for (const name of ["TSENTA_API_URL", "SITE_URL", "CRON_SECRET", "EMAIL_API_KEY"]) delete process.env[name];
  Object.assign(process.env, { DATABASE_URL: "postgres://db", AIHAWK_SECRET: "s".repeat(32), TSENTA_API_KEY: "sk_1" });
});
afterEach(() => {
  for (const name of Object.keys(process.env)) if (!(name in before)) delete process.env[name];
  Object.assign(process.env, before);
});

test("the three settings are enough, the rest has defaults", () => {
  expect(env()).toMatchObject({ SITE_URL, EMAIL_API_URL: "https://api.resend.com" });
  expect(env().TSENTA_API_URL).toStartWith("https://");
  expect([env().CRON_SECRET, env().EMAIL_API_KEY]).toEqual([undefined, undefined]);
});

test("what is missing or wrong is named, all of it at once, and no value is shown", () => {
  delete process.env.DATABASE_URL;
  process.env.AIHAWK_SECRET = "too-short-secret";
  const read = () => env();
  expect(read).toThrow(/DATABASE_URL.*AIHAWK_SECRET needs 32 bytes or more/);
  expect(read).not.toThrow(/too-short-secret/);
});
