import { expect, test } from "bun:test";
import { type Answer, patiently, refusal } from "./answer";

test("what the person waits for is asked for again after a bad moment, and not for ever", async () => {
  let asked = 0;
  const later = async (): Promise<Answer<string>> => {
    asked += 1;
    if (asked === 1) throw new TypeError("Failed to fetch");
    return asked === 2 ? refusal("unavailable", "Not now.") : { ok: true, value: "here" };
  };
  expect(await patiently(later, [1, 1])).toEqual({ ok: true, value: "here" });
  expect(asked).toBe(3);
  expect(await patiently(() => Promise.reject(new TypeError("Failed to fetch")), [1])).toBeNull();
});
