"use client";

import { type ReactNode, useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { cx } from "../cx";
import { Top } from "../heading";
import { Mark } from "../status";

type Side = "edit" | "preview";

/** What stands in the place of the one button once it has done its work. */
export const Settled = ({ children }: { children: ReactNode }) => (
  <span data-settled tabIndex={-1} className="flex items-center gap-2 outline-none">
    <Mark tone="done" /> {children}
  </span>
);
/** The button that was pressed is gone with that, so the focus goes to what took its place. Of the two only the one in sight takes it. */
export const focusSettled = () => {
  for (const one of document.querySelectorAll<HTMLElement>("[data-settled]")) one.focus();
};

/**
 * Where a resume is worked on: the writing on the left, and on the right, past a thin line, the paper it makes, in sight
 * however long the writing gets. A phone shows one at a time.
 */
export function ResumeDesk({
  title,
  about,
  state,
  trouble,
  action,
  editName = "Edit",
  children,
  preview,
}: {
  title: string;
  about?: ReactNode;
  /** How saving goes. */
  state?: ReactNode;
  /** What keeps it from being saved, in sight wherever the person is on the page. */
  trouble?: string | null;
  /** The one thing to do with it, on a phone. A wide screen has it over the preview. */
  action: ReactNode;
  editName?: string;
  children: ReactNode;
  /** `show` brings the writing to the front, to jump to a place in it. */
  preview: (show: () => void) => ReactNode;
}) {
  const [side, setSide] = useState<Side>("edit");
  const id = useId();
  /** How far down each side was left: someone who looks at the preview comes back to the line they were writing. */
  const tops = useRef({ edit: 0, preview: 0 });
  const turn = (to: Side) => {
    if (to === side) return;
    tops.current[side] = window.scrollY;
    flushSync(() => setSide(to));
    window.scrollTo({ top: tops.current[to] });
  };
  const tab = (of: Side, name: string) => (
    <button
      key={of}
      type="button"
      role="tab"
      id={`${id}-${of}-tab`}
      aria-controls={`${id}-${of}`}
      aria-selected={side === of}
      tabIndex={side === of ? 0 : -1}
      onClick={() => turn(of)}
      onKeyDown={(event) => {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        const other = of === "edit" ? "preview" : "edit";
        turn(other);
        document.getElementById(`${id}-${other}-tab`)?.focus();
      }}
      className="display relative px-1 text-d4 text-muted aria-selected:text-ink aria-selected:after:absolute aria-selected:after:inset-x-1 aria-selected:after:-bottom-px aria-selected:after:h-px aria-selected:after:bg-ink"
    >
      {name}
    </button>
  );
  const panel = (of: Side) => ({ id: `${id}-${of}`, role: "tabpanel", "aria-labelledby": `${id}-${of}-tab` });
  const wrong = trouble && (
    <p role="alert" className="text-pretty text-bad leading-snug">
      {trouble}
    </p>
  );
  return (
    <main id="main">
      <div data-tabs className="sticky top-(--bar) z-20 border-rule border-b bg-ground px-4 lg:hidden">
        <div className="flex min-h-15 items-stretch gap-2 min-[22.5rem]:gap-4">
          <div role="tablist" aria-label="Resume" className="-ml-1 flex items-stretch gap-2 min-[22.5rem]:gap-4">
            {tab("edit", editName)}
            {tab("preview", "Preview")}
          </div>
          <div className="ml-auto self-center">{action}</div>
        </div>
        {wrong && <div className="pb-2.5">{wrong}</div>}
      </div>
      <div className="lg:grid lg:grid-cols-2 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
        <div
          {...panel("edit")}
          className={cx("min-w-0 px-4 pb-24 lg:pr-8 lg:pl-5", side !== "edit" && "max-lg:hidden")}
        >
          <Top title={title}>{state}</Top>
          {about}
          {children}
        </div>
        <div
          {...panel("preview")}
          className={cx(
            "min-w-0 border-rule px-4 pt-2 pb-8 max-lg:min-h-[calc(100dvh-var(--bar)-8.75rem)] lg:sticky lg:top-0 lg:flex lg:h-dvh lg:flex-col lg:border-l lg:px-6 lg:pt-3.5 lg:pb-0",
            side !== "preview" && "max-lg:hidden",
          )}
        >
          {wrong && <div className="mb-3 max-lg:hidden">{wrong}</div>}
          {preview(() => turn("edit"))}
        </div>
      </div>
    </main>
  );
}
