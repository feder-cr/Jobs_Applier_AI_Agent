import { expect, test } from "bun:test";
import { afterSignIn, safeNext, signInPath, whySignIn } from "./next-param";

test("a path of this site is kept, with its query and its place on the page", () => {
  for (const path of ["/applications", "/jobs?title=Baker&place=Lyon", "/oauth/authorize?client_id=a%2Fb#x", "/"]) {
    expect(safeNext(path)).toBe(path);
  }
});

test("no address leads to another site after signing in", () => {
  for (const path of [
    "https://evil.example",
    "//evil.example",
    "/\\evil.example",
    "/\\/evil.example",
    "/\t/evil.example",
    "/\n/evil.example",
    "/.//evil.example",
    "/x/..//evil.example",
    "javascript:alert(1)",
    "evil.example",
    " //evil.example",
    "",
    `/${"a".repeat(4000)}`,
    ["/jobs", "/packs"],
    undefined,
  ]) {
    expect(safeNext(path)).toBe("/jobs");
  }
});

test("signing in never leads back to signing in", () => {
  expect(safeNext("/sign-in?next=/sign-in")).toBe("/jobs");
});

test("the way to sign in remembers where the person was, unless they get there anyway", () => {
  expect(signInPath("/applications/app_1/review?x=1&y=2")).toBe(
    "/sign-in?next=%2Fapplications%2Fapp_1%2Freview%3Fx%3D1%26y%3D2",
  );
  for (const path of ["/jobs", null, undefined, "//evil.example"]) expect(signInPath(path)).toBe("/sign-in");
});

test("someone new sets things up first, unless they came to connect an app", () => {
  expect(afterSignIn("/jobs", true)).toBe("/start");
  expect(afterSignIn("/oauth/authorize?client_id=x", true)).toBe("/oauth/authorize?client_id=x");
  expect(afterSignIn("/jobs", false)).toBe("/jobs");
});

test("someone an app or a program sent here reads why they have to sign in first", () => {
  expect(whySignIn("/oauth/authorize?client_id=x")).toContain("An app");
  expect(whySignIn("/link?code=BCDF-GHJK")).toContain("your computer");
  for (const next of ["/jobs", "/links", "/"]) expect(whySignIn(next)).toBeNull();
});
