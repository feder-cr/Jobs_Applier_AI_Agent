"use client";

import { type ReactNode, useEffect, useRef, useState } from "react";
import type { ResumeDocument, ResumeLook } from "@/contract/schema";
import { fileNameFor, texts } from "@/resume/document";
import type { Answer, Refusal } from "@/site/answer";
import { placesOf, placeWords } from "@/site/resume-form";
import { plural } from "@/site/words";
import { Button } from "../button";
import { cx } from "../cx";
import { Trouble } from "../empty";
import { useAct } from "../use-act";

export interface Preview {
  /** The last one that could be drawn. */
  pdf: Uint8Array | null;
  trouble: Refusal | null;
  /** The PDF is what the form says now. */
  current: boolean;
}

const PAUSE = 800;

/** After how many seconds to ask again, or 0 when the resume has to change first. */
const passesIn = ({ code, extra }: Refusal) =>
  code === "no_answer" ? 5 : code === "rate_limited" ? Number(extra.retryAfterSeconds ?? 20) : 0;

/** The PDF of what is written, drawn by the server a moment after the last key. */
export function usePreview(document: ResumeDocument, look: ResumeLook): Preview {
  const { run } = useAct();
  const [drawn, setDrawn] = useState<{ of: string; pdf: Uint8Array | null; trouble: Refusal | null }>();
  const wanted = JSON.stringify({ document, look });
  const settled = useRef<string>(undefined);
  useEffect(() => {
    if (settled.current === wanted) return;
    const stop = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const draw = async () => {
      const answer = await run(async (): Promise<Answer<Uint8Array>> => {
        const response = await fetch("/data/resume", { method: "POST", body: wanted, signal: stop.signal });
        if (!response.headers.get("Content-Type")?.includes("pdf")) return response.json();
        return { ok: true, value: new Uint8Array(await response.arrayBuffer()) };
      });
      if (stop.signal.aborted) return;
      // Both pass, and nobody should have to change their resume to see it again. Going back to the words before counts too.
      const wait = answer.ok ? 0 : passesIn(answer);
      settled.current = wait ? "" : wanted;
      if (wait) timer = setTimeout(draw, wait * 1000);
      if (answer.ok) setDrawn({ of: wanted, pdf: answer.value, trouble: null });
      else setDrawn((had) => ({ of: wanted, pdf: had?.pdf ?? null, trouble: answer }));
    };
    timer = setTimeout(draw, settled.current === undefined ? 0 : PAUSE);
    return () => {
      clearTimeout(timer);
      stop.abort();
    };
  }, [wanted, run]);
  return { pdf: drawn?.pdf ?? null, trouble: drawn?.trouble ?? null, current: drawn?.of === wanted };
}

/** The PDF itself, page by page, as white paper with a thin edge, and in words what kept it from being drawn. */
export function PreviewPane({
  preview: { pdf, trouble, current },
  document,
  onPlace,
  action,
  templates,
  paper,
}: {
  preview: Preview;
  document: ResumeDocument;
  onPlace?: (path: string) => void;
  /** The one thing to do with it, over the page on a wide screen. */
  action: ReactNode;
  /** The small pages to choose from, over the big one. */
  templates?: ReactNode;
  /** What else can be chosen about it, in the line above it. */
  paper?: ReactNode;
}) {
  const [pages, setPages] = useState(0);
  const characters = (trouble?.extra.characters ?? []) as string[];
  // The address of the account is there from the start.
  const isEmpty = texts(document).every(([path]) => path.endsWith("email"));
  const download = () => {
    if (!pdf) return;
    const url = URL.createObjectURL(new Blob([pdf.slice()], { type: "application/pdf" }));
    const link = window.document.createElement("a");
    link.href = url;
    link.download = fileNameFor(document);
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div
        className={cx(
          "mb-3 flex min-h-11 flex-wrap items-center gap-x-4 gap-y-1.5",
          // A narrow pane has no room for all of it in one line: how long it is and the download go beside the templates.
          !!templates && "lg:max-xl:grid lg:max-xl:grid-cols-[auto_1fr_auto] lg:max-xl:gap-x-3 lg:max-xl:gap-y-0",
        )}
      >
        <div aria-live="polite" className="contents">
          <p className="lg:max-xl:col-start-3 lg:max-xl:row-start-2 lg:max-xl:justify-self-end">
            {!current ? "Drawing" : pages > 0 && plural(pages, "page")}
          </p>
          {pages > 2 && (
            <p className="order-1 w-full text-muted text-sm lg:max-xl:col-span-full lg:max-xl:row-start-4">
              Most people who hire prefer one or two.
            </p>
          )}
        </div>
        {paper && <div className="flex flex-wrap gap-x-4 lg:max-xl:gap-x-3">{paper}</div>}
        <Button
          look="quiet"
          onClick={download}
          disabled={!pdf || !current || trouble !== null}
          className="-mr-1.5 ml-auto lg:max-xl:col-start-3 lg:max-xl:row-start-3 xl:mr-0"
        >
          Download
        </Button>
        <div className="empty:hidden max-lg:hidden lg:max-xl:col-span-2 lg:max-xl:col-start-2 lg:max-xl:row-start-1 lg:max-xl:justify-self-end">
          {action}
        </div>
        {templates && (
          <div className="order-1 w-full lg:max-xl:col-span-2 lg:max-xl:row-span-2 lg:max-xl:row-start-2">
            {templates}
          </div>
        )}
      </div>
      {trouble && (
        <div className="mb-4">
          <Trouble message={trouble.message}>
            {onPlace && characters.length > 0 && (
              <ul className="flex flex-wrap gap-x-5">
                {placesOf(document, characters)
                  .slice(0, 6)
                  .map((path) => (
                    <li key={path}>
                      <button type="button" onClick={() => onPlace(path)} className="link pointer-coarse:min-h-11">
                        {placeWords(document, path)}
                      </button>
                    </li>
                  ))}
              </ul>
            )}
          </Trouble>
        </div>
      )}
      <section
        aria-label="Pages of the resume"
        // biome-ignore lint/a11y/noNoninteractiveTabindex: it scrolls by itself on a wide screen, and without a mouse too
        tabIndex={0}
        className="min-h-0 flex-1 rounded-t [scrollbar-color:var(--muted)_transparent] -outline-offset-2 [scrollbar-width:none] lg:overflow-y-auto"
      >
        <div className={cx("relative mx-auto max-w-[52rem]", trouble && "opacity-40")}>
          <Pages pdf={pdf} onPages={setPages} />
          {/* The paper is white in dark mode too, so what lies on it is dark. */}
          {isEmpty && !trouble && (
            <p className="display pointer-events-none absolute inset-x-[10%] top-[12%] max-w-[16ch] text-d4 text-pupil">
              What you write shows up here as the page a company reads.
            </p>
          )}
        </div>
      </section>
    </div>
  );
}

/** The paper before there is anything on it. It is white at night too, as the PDF is. */
const BlankPage = () => (
  <svg viewBox="0 0 210 297" className="block w-full rounded-lg border border-rule" aria-hidden="true">
    <rect width="210" height="297" fill="white" />
  </svg>
);

/** Wide enough to stay sharp on a phone that is held sideways, and light enough for its memory. */
const WIDTH = 1360;

/**
 * PDF.js draws the file on a canvas. The browser's own viewer would need a frame, which the content policy forbids, and
 * a phone shows only the first page in one.
 */
function Pages({ pdf, onPages }: { pdf: Uint8Array | null; onPages: (pages: number) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [failed, setFailed] = useState(false);
  /** The empty paper stays until the first page is drawn. */
  const [isDrawn, setDrawn] = useState(false);
  useEffect(() => {
    if (!pdf) return;
    let gone = false;
    const show = async () => {
      const { getDocumentProxy } = await import("unpdf");
      // PDF.js keeps the bytes it is given, and the download needs them.
      const file = await getDocumentProxy(pdf.slice(), { verbosity: 0 });
      const canvases: HTMLCanvasElement[] = [];
      for (let number = 1; number <= file.numPages && !gone; number++) {
        const page = await file.getPage(number);
        const viewport = page.getViewport({ scale: WIDTH / page.getViewport({ scale: 1 }).width });
        const canvas = window.document.createElement("canvas");
        canvas.width = viewport.width;
        canvas.height = viewport.height;
        canvas.className = "sheet block h-auto w-full border border-rule";
        canvas.role = "img";
        canvas.ariaLabel = `Page ${number} of ${file.numPages} of the resume`;
        await page.render({ canvas, viewport }).promise;
        canvases.push(canvas);
      }
      await file.loadingTask.destroy();
      if (gone) return;
      // All at once, so that the old pages stay until the new ones are there.
      box.current?.replaceChildren(...canvases);
      onPages(canvases.length);
      setDrawn(true);
      setFailed(false);
    };
    show().catch(() => !gone && setFailed(true));
    return () => {
      gone = true;
    };
  }, [pdf, onPages]);
  return (
    <>
      {failed && <p>Your browser cannot show the page here. Download it to see it.</p>}
      {!isDrawn && !failed && <BlankPage />}
      <div ref={box} className={cx("grid gap-4 lg:pb-6", failed && "hidden")} />
    </>
  );
}
