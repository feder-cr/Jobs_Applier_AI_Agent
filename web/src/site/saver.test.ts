import { expect, test } from "bun:test";
import type { Answer } from "./answer";
import { refusal } from "./answer";
import { allSaved, isSaving, type Saved, Saver } from "./saver";

/** A server that answers when it is told to. */
function desk(wait = 5) {
  const sent: string[] = [];
  const answers: ((answer: Answer<unknown> | Error) => void)[] = [];
  const said: Saved[] = [];
  const work = (written: string) => ({
    written,
    on: true,
    save: () => {
      sent.push(written);
      return new Promise<Answer<unknown>>((resolve, reject) =>
        answers.push((answer) => (answer instanceof Error ? reject(answer) : resolve(answer))),
      );
    },
  });
  const saver = new Saver(work("a"), (saved) => said.push(saved), wait);
  const answer = async (now: Answer<unknown> | Error = { ok: true, value: null }) => {
    answers.shift()?.(now);
    await Bun.sleep(0);
  };
  return { saver, sent, said, answer, write: (text: string) => (saver.latest = work(text)) };
}

test("one save waits for the other, and what was written meanwhile follows", async () => {
  const { saver, sent, said, answer, write } = desk();
  expect(await saver.flush()).toBe(true);
  expect(sent).toEqual([]);
  write("ab");
  const flushed = saver.flush();
  write("abc");
  expect(saver.isDone).toBe(false);
  saver.flush();
  expect(sent).toEqual(["ab"]);
  await answer();
  expect(sent).toEqual(["ab", "abc"]);
  expect(isSaving()).toBe(true);
  await answer();
  expect(await flushed).toBe(true);
  expect(said.at(-1)).toEqual({ state: "Saved", why: null });
  await allSaved();
  expect([saver.isDone, isSaving()]).toEqual([true, false]);
});

test("nothing is called saved while newer words wait", async () => {
  const { saver, said, answer, write } = desk();
  write("ab");
  const flushed = saver.flush();
  write("abc");
  await answer();
  expect(await flushed).toBe(false);
  expect(said).toEqual([{ state: "Saving", why: null }]);
});

test("a save without an answer is tried again, and a refusal is said in its own words and not repeated", async () => {
  const { saver, sent, said, answer, write } = desk();
  write("ab");
  const first = saver.flush();
  await answer(new TypeError("Failed to fetch"));
  expect(await first).toBe(false);
  expect(said.at(-1)).toMatchObject({ state: "Not saved", why: expect.stringContaining("did not answer") });
  await Bun.sleep(20);
  expect(sent).toEqual(["ab", "ab"]);
  await answer(refusal("resume_too_long", "Shorten it."));
  expect(said.at(-1)).toEqual({ state: "Not saved", why: "Shorten it." });
  await Bun.sleep(20);
  expect(sent).toHaveLength(2);
  expect(saver.isDone).toBe(false);
});

test("nothing is saved once saving is off", async () => {
  const { saver, sent } = desk();
  saver.latest = { ...saver.latest, written: "ab", on: false };
  expect(await saver.flush()).toBe(true);
  expect(sent).toEqual([]);
});
