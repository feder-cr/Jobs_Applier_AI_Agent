import { expect, test } from "bun:test";
import type { ReviewField } from "../../contract/schema";
import { db } from "../db";
import { readyPerson, signedInPerson, testServer } from "../testing";
import { checkDrafts } from "./drafts";

testServer();

const field = (changes: Partial<ReviewField>): ReviewField => ({
  fieldId: "q",
  section: null,
  label: "A question",
  kind: "text",
  value: null,
  shown: null,
  options: null,
  required: true,
  editable: true,
  needsAnswer: true,
  fileName: null,
  removable: false,
  links: [],
  draft: null,
  ...changes,
});
const options = [
  { label: "Weekdays", value: "a" },
  { label: "Weekends", value: "b" },
];

/** What is kept of this answer, or null when it is refused. */
const kept = (changes: Partial<ReviewField>, value: string | string[]) =>
  checkDrafts([field(changes)], [{ fieldId: "q", value, basis: "The resume." }]).good[0]?.value ?? null;

test("an answer is kept in the way the form takes it", () => {
  expect(kept({}, "  Three years  ")).toBe("Three years");
  expect(kept({}, "   ")).toBeNull();
  expect(kept({}, ["one", "two"])).toBeNull();
  expect(kept({ kind: "radio", options }, "b")).toBe("b");
  expect(kept({ kind: "radio", options }, "weekends")).toBe("b");
  expect(kept({ kind: "radio", options }, ["a", "b"])).toBeNull();
  expect(kept({ kind: "radio", options }, "Nights")).toBeNull();
  expect(kept({ kind: "multi_select", options }, ["a", "Weekends", "a"])).toEqual(["a", "b"]);
  expect(kept({ kind: "multi_select", options }, ["a", "Nights"])).toBeNull();
  expect(kept({ kind: "boolean" }, "Yes")).toBe("true");
  expect(kept({ kind: "boolean" }, "false")).toBe("false");
  expect(kept({ kind: "boolean" }, "perhaps")).toBeNull();
});

test("an upload, a fixed answer and an answer without a basis take no draft", () => {
  for (const changes of [{ kind: "file" }, { kind: "display" }, { editable: false }])
    expect(kept(changes, "x")).toBeNull();
  expect(checkDrafts([field({})], [{ fieldId: "q", value: "x", basis: "  " }]).good).toEqual([]);
  expect(checkDrafts([field({})], [{ fieldId: "other", value: "x", basis: "The resume." }]).good).toEqual([]);
});

test("a score is the person's own, is replaced by a newer one, and is sealed", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.doe@example.com");
  const score = (value: number, reason: string) => ({ listingId: "job_austin", score: { value, reason } });
  expect(await jane.api.ai.saveScores([score(2, "First."), score(3, "Knows\nGo.")])).toEqual({ saved: 1 });
  expect((await jane.api.job("job_austin")).score).toEqual({ value: 3, reason: "Knows Go." });
  expect((await john.api.job("job_austin")).score).toBeNull();
  await jane.api.ai.saveScores([score(5, "Second.")]);
  expect((await jane.api.job("job_austin")).score?.value).toBe(5);
  const { rows } = await db().query<{ content: Buffer }>("SELECT content FROM job_scores");
  expect(rows).toHaveLength(1);
  expect(rows[0]?.content.toString("latin1")).not.toContain("Second");
});

test("answers for someone else's application, or with one that does not fit, are not kept", async () => {
  const jane = await readyPerson("jane.drafts@example.com");
  const { results } = await jane.api.apply({ requestId: crypto.randomUUID(), jobs: [{ listingId: "job_austin" }] });
  const applicationId = results[0]?.ok ? results[0].application.applicationId : "";
  const { rows } = await db().query("SELECT sent_id FROM applications WHERE id = $1", [applicationId]);
  jane.service.askReview(rows[0].sent_id);
  const good = { fieldId: "weekends", value: "1", basis: "Jane said so." };
  const john = await readyPerson("john.drafts@example.com");
  await expect(john.api.ai.saveAnswerDrafts(applicationId, [good])).rejects.toMatchObject({ status: 404 });
  const wrong = { fieldId: "weekends", value: "Perhaps", basis: "A guess." };
  const first = { fieldId: "first_name", value: "Janet", basis: "A guess." };
  await expect(jane.api.ai.saveAnswerDrafts(applicationId, [first, wrong])).rejects.toMatchObject({
    code: "wrong_drafts",
    extra: { problems: [{ fieldId: "weekends" }] },
  });
  const drafts = async () => (await jane.api.review(applicationId)).fields.flatMap(({ draft }) => draft ?? []);
  expect(await drafts()).toEqual([]);
  await jane.api.ai.saveAnswerDrafts(applicationId, [good]);
  expect(await drafts()).toEqual([{ value: "1", basis: "Jane said so." }]);

  await jane.api.deleteData();
  expect((await db().query("SELECT 1 FROM answer_drafts")).rowCount).toBe(0);
});
