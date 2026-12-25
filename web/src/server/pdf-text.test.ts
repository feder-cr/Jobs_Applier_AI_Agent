import { expect, test } from "bun:test";
import { constants, deflateRawSync } from "node:zlib";
import { readPdf, readPdfResume } from "./pdf-text";
import { inventedPdf } from "./testing";

const MB = 1024 * 1024;

/** A small file whose one page unpacks to this many megabytes of the same words. */
function hugePdf(words: string, megabytes: number): Uint8Array {
  const piece = deflateRawSync(words.repeat(MB / words.length), { finishFlush: constants.Z_FULL_FLUSH });
  const page = Buffer.concat([Buffer.from([0x78, 0x9c]), ...Array(megabytes).fill(piece), Buffer.from([3, 0])]);
  const [head, tail] = Buffer.from(inventedPdf([""]))
    .toString("latin1")
    .split(/<< \/Length .*?endstream/s);
  const stream = `<< /Filter /FlateDecode /Length ${page.length} >>\nstream\n${page.toString("latin1")}\nendstream`;
  return Buffer.from(`${head}${stream}${tail}`, "latin1");
}

/** How long the server answered nobody, and how much memory it took, while this ran. */
async function strain<Result>(work: () => Promise<Result>) {
  const before = process.memoryUsage.rss();
  let last = performance.now();
  let blocked = 0;
  let memory = 0;
  const look = setInterval(() => {
    blocked = Math.max(blocked, performance.now() - last);
    memory = Math.max(memory, process.memoryUsage.rss() - before);
    last = performance.now();
  }, 10);
  const result = await work();
  clearInterval(look);
  return { result, blocked, memory: memory / MB };
}

test("a PDF is read, its text and its parts", async () => {
  expect((await readPdf(inventedPdf()))?.text).toStartWith("Jane Doe\njane.doe@example.com");
  expect((await readPdfResume(inventedPdf()))?.document.basics.name).toBe("Jane Doe");
});

test("a damaged PDF is no text, and the next one is read as ever", async () => {
  const noPages = Buffer.from(inventedPdf()).toString("latin1").replace("/Kids [3 0 R]", "/Kids [4 0 R]");
  expect(await readPdf(Buffer.from(noPages, "latin1"))).toBeNull();
  expect(await readPdf(Buffer.from("%PDF-1.4 broken"))).toBeNull();
  expect((await readPdf(inventedPdf()))?.text).toStartWith("Jane Doe");
});

test.each([
  ["words without end", "BT /F1 11 Tf (engineer) Tj ET\n", 100],
  ["gigabytes of nothing", " ", 4000],
])(
  "a file that unpacks to %s is stopped, and holds up nobody",
  async (_, words, megabytes) => {
    const file = hugePdf(words, megabytes);
    expect(file.length).toBeLessThan(4 * MB);
    const { result, blocked, memory } = await strain(() => Promise.all([readPdf(file), readPdf(inventedPdf())]));
    expect(result[0]).toBeNull();
    expect(result[1]?.text).toStartWith("Jane Doe"); // the one after it, once it is gone
    expect(blocked).toBeLessThan(1000);
    expect(memory).toBeLessThan(600);
  },
  20_000,
);
