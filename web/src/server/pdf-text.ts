// Opens the PDFs that people upload. A small file can unpack to gigabytes, so they are read in a thread of their own,
// which is ended when one takes more than a resume needs. Meanwhile the server goes on answering everyone else.
import { Worker } from "node:worker_threads";
import type { ReadResume } from "../resume/read";
import { log, logFailure } from "./log";

export interface PdfText {
  /** Line by line, in the order the file has them. */
  text: string;
  /** The addresses behind its words, "LinkedIn" for one. */
  links: string[];
}

const LONGEST = 5000;
const MOST_MEMORY = 400 * 1024 * 1024;

/** Null when the file is damaged, locked with a password, made to be slow, or no PDF at all. */
export const readPdf = (bytes: Uint8Array) => read<PdfText>(bytes, "text");

/** The parts of the resume in it. Null as above, and when it does not read as a resume. */
export const readPdfResume = (bytes: Uint8Array) => read<ReadResume>(bytes, "resume");

type As = "text" | "resume";

/** One file at a time: the memory of a thread shows only in that of the whole server. */
let last: Promise<unknown> = Promise.resolve();
function read<Result>(bytes: Uint8Array, as: As): Promise<Result | null> {
  const mine = last.then(() => readNow<Result>(bytes, as));
  last = mine.catch(() => null); // one that failed is no reason not to read the next
  return mine;
}

/** Kept for the next file, unless this one had to be stopped. */
let thread: Worker | null = null;

function newThread(): Worker {
  const worker = new Worker(new URL("./pdf-worker.ts", import.meta.url));
  worker.on("error", (error) => logFailure("pdf_thread_failed", error)); // and then it exits
  worker.on("exit", () => {
    if (thread === worker) thread = null;
  });
  return worker;
}

function readNow<Result>(bytes: Uint8Array, as: As): Promise<Result | null> {
  thread ??= newThread();
  const worker = thread;
  const before = process.memoryUsage.rss();
  const from = Date.now();
  return new Promise((resolve) => {
    const watch = setInterval(() => {
      const milliseconds = Date.now() - from;
      const memory = process.memoryUsage.rss() - before;
      if (milliseconds < LONGEST && memory < MOST_MEMORY) return;
      log("pdf_stopped", { milliseconds, memory, bytes: bytes.length });
      clearInterval(watch);
      worker.terminate();
    }, 50);
    const done = (result: Result | null) => {
      clearInterval(watch);
      worker.off("message", done).off("exit", gone);
      worker.unref();
      resolve(result);
    };
    const gone = () => done(null);
    worker.on("message", done).on("exit", gone);
    worker.ref();
    worker.postMessage({ bytes: new Uint8Array(bytes), as });
  });
}
