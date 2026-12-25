// The words people read, held to the way AIHawk talks.
import { expect, test } from "bun:test";
import { Glob } from "bun";
import { TERMS_VERSION } from "@/server/offer";

const root = `${import.meta.dir}/..`;
const OTHERS = /^app\/(api|mcp|oauth|\.well-known)\//;

const files = [...new Glob("{app,ui,site}/**/*.{ts,tsx,txt}").scanSync(root)].filter(
  (file) => !OTHERS.test(file) && !/\.test\.tsx?$/.test(file),
);
const pages = await Promise.all(files.map(async (file) => ({ file, text: await Bun.file(`${root}/${file}`).text() })));

function found(pattern: RegExp): string[] {
  return pages.flatMap(({ file, text }) =>
    text.split("\n").flatMap((line, at) => (pattern.test(line) ? [`${file}:${at + 1} ${line.trim()}`] : [])),
  );
}

test("the guard reads the pages", () => {
  expect(files).toContain("app/page.tsx");
  expect(files.length).toBeGreaterThan(80);
});

test("no dashes that join sentences, no shouting, no emoji", () => {
  expect(found(/[\u2013\u2014]|&[mn]dash;/)).toEqual([]);
  expect(found(/[a-z’.]!(?=["'`<]|\s+[A-Z<]|\s*$)/i)).toEqual([]);
  expect(found(/\p{Extended_Pictographic}/u)).toEqual([]);
});

test("no promises nobody can keep, and no counts that go stale", () => {
  expect(found(/guarant/i)).toEqual([]);
  expect(
    found(
      /\b(thousands|millions|billions) of\b|\b\d[\d,.]*\+? ?(k|m|million|thousand)?\+? (jobs|postings|companies)\b/i,
    ),
  ).toEqual([]);
});

test("what one agrees to before a code is sent is said in full, with both links", async () => {
  const page = (await Bun.file(`${root}/app/sign-in/sign-in.tsx`).text()).replace(/\s+/g, " ");
  expect(page).toContain(
    "Your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms for you.",
  );
  expect(page).toContain('href="/terms"');
  expect(page).toContain('href="/privacy"');
});

test("the two legal pages carry the date that is stored with everyone who accepts them", async () => {
  for (const page of ["terms", "privacy"]) {
    expect(await Bun.file(`${root}/app/(legal)/${page}/page.tsx`).text()).toContain(`date="${TERMS_VERSION}"`);
  }
});

test("the review says that a site may keep a draft and that nothing is submitted before a yes", async () => {
  const says = "Some companies’ sites save a draft while you review it. Nothing is submitted until you approve.";
  for (const file of ["applications/[applicationId]/review/review-desk.tsx", "jobs/apply-dialog.tsx"]) {
    expect((await Bun.file(`${root}/app/(app)/${file}`).text()).replace(/\s+/g, " ")).toContain(says);
  }
});
