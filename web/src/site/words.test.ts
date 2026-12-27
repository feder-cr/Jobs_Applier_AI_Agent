import { expect, test } from "bun:test";
import { applicationStatus } from "@/contract/schema";
import { dollars, fileSize, placeWords, plural, roughly, statusWords, whyNot } from "./words";

test("every status has words of its own, and only what waits for the person says so", () => {
  const said = applicationStatus.options.map((status) => statusWords({ status, review: false, confirmed: null }));
  expect(new Set(said.map(({ words }) => words)).size).toBe(said.length);
  const waiting = applicationStatus.options.filter((_, at) => said[at]?.tone === "waiting");
  expect(waiting).toEqual(["needs_review", "needs_answers"]);
});

test("sent is called confirmed only when the company confirmed it", () => {
  const sent = (confirmed: boolean | null) => statusWords({ status: "sent", review: true, confirmed }).words;
  expect([sent(true), sent(false), sent(null)]).toEqual(["Sent and confirmed", "Sent", "Sent"]);
});

test("an application that may have arrived is neither sent nor failed", () => {
  expect(statusWords({ status: "not_confirmed", review: true, confirmed: null })).toEqual({
    words: "May have arrived",
    tone: "unsure",
  });
});

test("a row says why one was not sent, and never more than it knows", () => {
  expect(["job_closed", "review_rejected", "a_new_reason"].map(whyNot)).toEqual([
    "Job closed",
    "You said no",
    "Not sent",
  ]);
});

test("numbers read as people write them", () => {
  expect([1, 2, 1000].map((n) => plural(n, "application"))).toEqual([
    "1 application",
    "2 applications",
    "1,000 applications",
  ]);
  expect([600, 1500, 6, 950].map(dollars)).toEqual(["$6", "$15", "$0.06", "$9.50"]);
  expect([12, 81_234, 1_572_864].map(fileSize)).toEqual(["1 KB", "79 KB", "1.5 MB"]);
});

test("time is told in one unit, before and after", () => {
  const now = Date.parse("2026-12-20T12:00:00Z");
  const at = (minutes: number) => roughly(new Date(now + minutes * 60_000).toISOString(), now);
  expect([0, -12, 47 * 60, -5 * 1440, -40 * 1440].map(at)).toEqual(["now", "12 min", "47 h", "5 d", "Nov 10"]);
});

test("a place says how the work is done only when that adds something", () => {
  expect(placeWords({ locations: ["Berlin, Germany"], workplace: "hybrid" })).toBe("Berlin, Germany, hybrid");
  expect(placeWords({ locations: ["Remote, US"], workplace: "remote" })).toBe("Remote, US");
  expect(placeWords({ locations: ["Berlin", "Lyon", "Oslo"], workplace: null })).toBe("Berlin and 2 more");
  expect(placeWords({ locations: [], workplace: "remote" })).toBe("Remote");
});
