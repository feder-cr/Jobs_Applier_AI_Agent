import { afterAll, beforeEach, expect, test } from "bun:test";
import { type AiWork, keepWork, keptWork } from "./kept-work";

const real = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
const put = (storage: unknown) =>
  Object.defineProperty(globalThis, "localStorage", { value: storage, configurable: true });
let words: string | null = null;
beforeEach(() => {
  words = null;
  put({
    getItem: () => words,
    setItem: (_: string, given: string) => {
      words = given;
    },
  });
});
afterAll(() => {
  if (real) Object.defineProperty(globalThis, "localStorage", real);
  else Reflect.deleteProperty(globalThis, "localStorage");
});

const one = (taskId: string): AiWork => ({
  taskId,
  state: "working",
  message: null,
  asked: { kind: "score_jobs", listingIds: ["lst_1"] },
});

test("two tabs add to what is kept and take away from it, and neither loses what the other has", () => {
  keepWork("key_1", (had) => [...had, one("first tab")]);
  keepWork("key_1", (had) => [...had, one("second tab")]);
  expect(keptWork("key_1")).toEqual([one("first tab"), one("second tab")]);
  keepWork("key_1", (had) => had.filter(({ taskId }) => taskId !== "first tab"));
  expect(keptWork("key_1")).toEqual([one("second tab")]);
});

test("the next person at this browser does not see what the last one asked for", () => {
  keepWork("key_1", () => [one("a")]);
  expect(keptWork("key_2")).toEqual([]);
  keepWork("key_2", (had) => [...had, one("b")]);
  expect(keptWork("key_2")).toEqual([one("b")]);
});

test("a browser that keeps nothing, or something else, is no reason for the page not to open", () => {
  for (const other of [null, "", "{oops", "[1,null]", '{"who":"key_1","work":[{"taskId":"a","state":"working"}]}']) {
    words = other;
    expect(keptWork("key_1")).toEqual([]);
  }
  put({
    getItem: () => {
      throw new Error("SecurityError");
    },
    setItem: () => {
      throw new Error("SecurityError");
    },
  });
  expect(keptWork("key_1")).toEqual([]);
  expect(() => keepWork("key_1", () => [one("a")])).not.toThrow();
});
