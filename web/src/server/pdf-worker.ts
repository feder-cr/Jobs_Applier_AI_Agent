// The thread that opens PDFs, one after the other. pdf-text.ts starts it, and ends it when a file takes too long.
import { parentPort } from "node:worker_threads";
import { extractLinks, extractText, getDocumentProxy } from "unpdf";
import { readResume } from "../resume/read";
import { logFailure } from "./log";
import type { PdfText } from "./pdf-text";

/** No resume has more. */
const PAGES = Array.from({ length: 20 }, (_, index) => index + 1);
const MOST_CHARACTERS = 500_000;

async function readText(bytes: Uint8Array): Promise<PdfText | null> {
  try {
    const pdf = await getDocumentProxy(bytes, { verbosity: 0 });
    try {
      const { text } = await extractText(pdf, { pages: PAGES });
      const { links } = await extractLinks(pdf, { pages: PAGES });
      return { text: text.join("\n").slice(0, MOST_CHARACTERS), links: links.flat() };
    } finally {
      await pdf.loadingTask.destroy();
    }
  } catch (error) {
    const itsFault = error instanceof Error && /^(InvalidPDF|Password)/.test(error.name);
    if (!itsFault) logFailure("pdf_not_read", error);
    return null;
  }
}

parentPort?.on("message", async ({ bytes, as }: { bytes: Uint8Array; as: "text" | "resume" }) => {
  parentPort?.postMessage(await (as === "text" ? readText(bytes) : readResume(bytes)));
});
