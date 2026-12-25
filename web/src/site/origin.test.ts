import { expect, test } from "bun:test";
import { sameOrigin } from "./origin";

const from = (headers: Record<string, string>) => sameOrigin(new Headers({ host: "aihawk.example.com", ...headers }));

test("our own page may change things", () => {
  expect(from({ origin: "https://aihawk.example.com" })).toBe(true);
  expect(from({ origin: "https://aihawk.example.com", "sec-fetch-site": "same-origin" })).toBe(true);
});

test("behind a platform, the host is the one the visitor asked for", () => {
  const headers = { host: "internal:3000", "x-forwarded-host": "aihawk.example.com" };
  expect(from({ ...headers, origin: "https://aihawk.example.com" })).toBe(true);
  expect(from({ ...headers, origin: "https://internal:3000" })).toBe(false);
});

test("every other page may not", () => {
  for (const origin of [
    "https://evil.example",
    "https://aihawk.example.com.evil.example",
    "https://evil.aihawk.example.com",
    "https://aihawk.example.com:8443",
    "null",
    "aihawk.example.com",
  ]) {
    expect(from({ origin })).toBe(false);
  }
  expect(from({ origin: "https://aihawk.example.com", "sec-fetch-site": "cross-site" })).toBe(false);
  expect(from({ origin: "https://aihawk.example.com", "sec-fetch-site": "same-site" })).toBe(false);
});

test("a request that does not say where it comes from may not either", () => {
  expect(from({})).toBe(false);
  expect(sameOrigin(new Headers({ origin: "https://aihawk.example.com" }))).toBe(false);
});
