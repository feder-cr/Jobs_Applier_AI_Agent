"use client";

import { type ReactNode, useEffect, useId, useRef } from "react";
import { cx } from "./cx";

/** A question over the page. The browser's own dialog keeps the focus inside, closes on Escape and gives the focus back. */
export function Dialog({
  open,
  onClose,
  title,
  children,
  actions,
  wide,
  sheet,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  children: ReactNode;
  /** The buttons, on a line that stays in sight. The first is the main one. */
  actions?: ReactNode;
  wide?: boolean;
  /** Fills a phone's screen, for something to read. */
  sheet?: boolean;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => {
    const dialog = box.current;
    if (!dialog || dialog.open === open) return;
    if (open) {
      dialog.showModal();
      // The first thing read out is what this is about, unless one control is marked as the place to start.
      dialog.querySelector<HTMLElement>("[data-start], h2")?.focus();
    } else dialog.close();
  }, [open]);
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: Escape already closes it, a press beside it is for the mouse
    <dialog
      ref={box}
      aria-labelledby={titleId}
      onClose={onClose}
      onClick={(event) => event.target === event.currentTarget && onClose()}
      className={cx(
        "sheet slide-up m-0 mt-auto max-h-[92dvh] w-full max-w-none flex-col overflow-hidden rounded-b-none rounded-t-lg p-0 backdrop:bg-[#16120e]/35 open:flex",
        "sm:rise sm:m-auto sm:max-h-[86dvh] sm:rounded-b-lg",
        // In dark mode the page under it is as dark as it is, so a thin line says where it ends.
        "dark:border-edge/60 dark:border-t dark:backdrop:bg-black/60 dark:sm:border",
        wide ? "sm:max-w-2xl" : "sm:max-w-lg",
        sheet && "h-[92dvh]",
      )}
    >
      {open && (
        <>
          <header className="flex items-center justify-between gap-4 px-5 pt-5 pb-3 sm:px-7 pointer-coarse:pt-3 pointer-coarse:pb-2">
            <h2 id={titleId} tabIndex={-1} className="display min-w-0 text-d3 outline-none max-[22.5rem]:text-d4">
              {title}
            </h2>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close"
              className="-mr-3.75 grid size-11 shrink-0 place-items-center rounded-lg hover:bg-hover"
            >
              <svg viewBox="0 0 12 12" className="size-3.5" aria-hidden="true">
                <path d="M1 1l10 10M11 1L1 11" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" />
              </svg>
            </button>
          </header>
          <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-6 sm:px-7">{children}</div>
          {actions && (
            <footer
              className={cx(
                "flex flex-wrap items-center gap-3 px-5 pb-[max(1rem,env(safe-area-inset-bottom))] sm:px-7",
                // What is read goes on under them there.
                sheet ? "border-rule border-t pt-4" : "sm:pb-7",
              )}
            >
              {actions}
            </footer>
          )}
        </>
      )}
    </dialog>
  );
}
