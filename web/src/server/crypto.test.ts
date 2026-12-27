import { afterAll, beforeAll, expect, test } from "bun:test";
import { open, randomSecret, sameSecret, seal } from "./crypto";

const before = { ...process.env };
beforeAll(() => {
  Object.assign(process.env, { DATABASE_URL: "postgres://db", AIHAWK_SECRET: randomSecret(), TSENTA_API_KEY: "sk_1" });
});
afterAll(() => {
  Object.assign(process.env, before);
});

test("what was sealed opens again, text and bytes", () => {
  expect(open("details", "jane", seal("details", "jane", "Zoë, 東京")).toString()).toBe("Zoë, 東京");
  const pdf = crypto.getRandomValues(new Uint8Array(50_000));
  expect(open("resume", "jane", seal("resume", "jane", pdf)).equals(pdf)).toBe(true);
  expect(open("details", "jane", seal("details", "jane", "")).toString()).toBe("");
});

test("it opens for its owner and its purpose only", () => {
  const sealed = seal("details", "jane", "secret");
  expect(() => open("details", "john", sealed)).toThrow();
  expect(() => open("resume", "jane", sealed)).toThrow();
});

test("a change to any part of it is noticed", () => {
  const sealed = seal("details", "jane", "secret");
  for (let at = 0; at < sealed.length; at++) {
    const changed = Buffer.from(sealed);
    changed.writeUInt8(changed.readUInt8(at) ^ 1, at);
    expect(() => open("details", "jane", changed)).toThrow();
  }
  expect(() => open("details", "jane", sealed.subarray(0, 20))).toThrow();
});

test("the same text never seals to the same bytes, and shows nowhere in them", () => {
  const [one, other] = [seal("details", "jane", "secret"), seal("details", "jane", "secret")];
  expect(one.equals(other)).toBe(false);
  expect(one.includes("secret")).toBe(false);
});

test("another AIHAWK_SECRET opens nothing", () => {
  const sealed = seal("details", "jane", "secret");
  const secret = process.env.AIHAWK_SECRET;
  process.env.AIHAWK_SECRET = randomSecret();
  expect(() => open("details", "jane", sealed)).toThrow();
  process.env.AIHAWK_SECRET = secret;
});

test("secrets of any length can be compared", () => {
  expect(sameSecret("abc", "abc")).toBe(true);
  expect(sameSecret("abc", "abd")).toBe(false);
  expect(sameSecret("abc", "abcd")).toBe(false);
  expect(sameSecret("", "abc")).toBe(false);
});
