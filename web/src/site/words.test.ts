import { expect, test } from "bun:test";
import { applicationStatus } from "@/contract/schema";
import { dollars, fileSize, initials, placeWords, plural, roughly, statusWords, whereWords, whyNot } from "./words";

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

test("a place and a way of working, each with a sign of its own, are not said twice", () => {
  const where = (location: string, workplace: "remote" | "hybrid" | "onsite" | null = "remote") => {
    const { place, way } = whereWords({ locations: location ? [location] : [], workplace });
    return [place, way];
  };
  expect(where("Berlin, Germany", "hybrid")).toEqual(["Berlin, Germany", "Hybrid"]);
  expect(where("Remote, Europe")).toEqual(["Europe", "Remote"]);
  expect(where("Remote - US")).toEqual(["US", "Remote"]);
  expect(where("Remote (Any State)")).toEqual(["Any State", "Remote"]);
  expect(where("Austin, TX (Remote)")).toEqual(["Austin, TX", "Remote"]);
  expect(where("Remote")).toEqual(["", "Remote"]);
  expect(where("")).toEqual(["", "Remote"]);
  expect(where("Remote, Europe", null)).toEqual(["Remote, Europe", ""]);
  expect(where("Remoteville, ON")).toEqual(["Remoteville, ON", "Remote"]);
  expect(where("London / Remote")).toEqual(["London", "Remote"]);
  expect(where("Remote; US")).toEqual(["US", "Remote"]);
  expect(where("Remote (US)")).toEqual(["US", "Remote"]);
  for (const whole of ["Fully Remote", "Hybrid Remote", "Remote or On-site"])
    expect(where(whole)).toEqual(["", "Remote"]);
  // What cannot be taken apart is left as the company wrote it.
  for (const whole of ["Remote or New York", "Remote (US) or London (UK)", "US Remote", "Remote-first, Berlin"])
    expect(where(whole)).toEqual([whole, "Remote"]);
  expect(whereWords({ locations: ["Remote", "Oslo", "Lyon"], workplace: "remote" }).place).toBe("Oslo and 1 more");
});

test("a company without a logo has its first letters", () => {
  expect(["Pell & Marlow", "Northwind", "3M", "élan vital group", "日本 会社", "🦊", " "].map(initials)).toEqual([
    "PM",
    "N",
    "3",
    "ÉV",
    "日会",
    "🦊",
    "",
  ]);
});
