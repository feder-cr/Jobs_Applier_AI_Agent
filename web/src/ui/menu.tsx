"use client";

import { type ReactNode, useId, useRef } from "react";
import { cx } from "./cx";

const EDGE = 8;

/**
 * Words that open a small sheet right under them. It is the browser's own popover: a press beside it or Escape closes it
 * and gives the focus back, and nothing around it can cut it off.
 */
export function Menu({
  name,
  words,
  on,
  onOpen,
  onClose,
  wide,
  children,
}: {
  /** What it is about, read out before the words when they do not say it. */
  name: string;
  words: ReactNode;
  /** Something is chosen in it. */
  on: boolean;
  onOpen: () => void;
  onClose: () => void;
  wide?: boolean;
  /** `close` puts it away, for a button in it. */
  children: (close: () => void) => ReactNode;
}) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  const place = () => {
    const from = button.current?.getBoundingClientRect();
    if (!from || !sheet.current) return;
    const { style, offsetWidth } = sheet.current;
    const room = document.documentElement.clientWidth - offsetWidth - EDGE;
    style.left = `${Math.max(EDGE, Math.min(from.left, room))}px`;
    style.top = `${from.bottom + 4}px`;
    style.maxHeight = `${window.innerHeight - from.bottom - 4 - EDGE}px`;
  };
  return (
    <>
      <button
        ref={button}
        type="button"
        popoverTarget={id}
        aria-haspopup="dialog"
        className={cx(
          "group flex h-11 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-1.5 hover:bg-hover",
          on ? "text-ink" : "text-muted hover:text-ink",
        )}
      >
        {on && <span className="sr-only">{name}: </span>}
        <span className={cx(on && "underline decoration-1 decoration-wait underline-offset-[5px]")}>{words}</span>
        <svg viewBox="0 0 12 12" className="size-3" aria-hidden="true">
          <path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" />
        </svg>
      </button>
      <div
        ref={sheet}
        id={id}
        popover="auto"
        role="dialog"
        aria-label={name}
        tabIndex={-1}
        // Before it is gone, and so before the press that closed it reaches what it was meant for.
        onBeforeToggle={(event) => {
          if (event.newState === "open") return onOpen();
          // A box in it keeps its last word when it is left. From here the browser still gives the focus back.
          const { currentTarget } = event;
          if (currentTarget.contains(document.activeElement)) currentTarget.focus({ preventScroll: true });
          onClose();
        }}
        onToggle={(event) => event.newState === "open" && place()}
        className={cx(
          "inset-auto m-0 overflow-y-auto rounded-lg border border-edge bg-field p-4 text-ink outline-none [scrollbar-width:thin]",
          wide ? "w-104" : "w-64",
        )}
      >
        {children(() => sheet.current?.hidePopover())}
      </div>
    </>
  );
}
