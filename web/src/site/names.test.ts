// AIHawk is a product of its own. The service behind it is named where the law asks who runs the website, in the one
// folder that talks to it and in the names of its two settings, and nowhere else: not in a page, an error or a comment.
import { expect, test } from "bun:test";
import { Glob } from "bun";

const root = `${import.meta.dir}/../../..`;
const NAME = /tsenta/i;
const ADAPTER = "web/src/server/tsenta/";
const LEGAL = ["web/src/app/(legal)/terms/page.tsx", "web/src/app/(legal)/privacy/page.tsx"];
/** What a line has to say to use the adapter, and the settings, one of them with what it is when left out. */
const ALLOWED = [
  /(\bfrom|\bimport\(?|\bmock\.module\(|\brequire\()\s*["'][^"']*tsenta[^"']*["']/g,
  /TSENTA_API_KEY|TSENTA_API_URL(: z\.url\(\)\.default\("[^"]*"\))?/g,
];

const files = [
  ...new Glob("web/src/**/*").scanSync({ cwd: root, dot: true }),
  ...new Glob("src/aihawk/**/*").scanSync({ cwd: root, dot: true }),
].filter((file) => !file.startsWith(ADAPTER) && !file.includes("__pycache__") && file !== "web/src/site/names.test.ts");

test("the guard reads the website and the terminal", () => {
  expect(files).toContain("web/src/app/opengraph-image.alt.txt");
  expect(files).toContain("src/aihawk/cli.py");
  expect(files.length).toBeGreaterThan(300);
});

test("nothing names the service behind AIHawk", async () => {
  const found = await Promise.all(
    files
      .filter((file) => !LEGAL.includes(file))
      .map(async (file) => {
        const lines = `${file}\n${await Bun.file(`${root}/${file}`).text()}`.split("\n");
        return lines.flatMap((line, at) => {
          const rest = ALLOWED.reduce((left, allowed) => left.replace(allowed, ""), line);
          return NAME.test(rest) ? [`${file}:${at} ${line.trim().slice(0, 160)}`] : [];
        });
      }),
  );
  expect(found.flat()).toEqual([]);
});

test("the terms and the privacy page say it once each", async () => {
  for (const file of LEGAL) {
    expect([file, (await Bun.file(`${root}/${file}`).text()).match(/tsenta/gi)?.length]).toEqual([file, 1]);
  }
});
