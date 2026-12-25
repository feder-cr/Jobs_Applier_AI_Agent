import { useEffect, useRef } from "react";
import { flushSync } from "react-dom";

/**
 * Closes a question whose answer takes away the button it was asked from. The browser would give the focus back to that
 * button and lose it with it, so it goes on to what `to` finds.
 */
export function handFocus(close: () => void, to: string) {
  flushSync(close);
  const next = document.querySelector<HTMLElement>(to);
  if (!next) return;
  if (next.tabIndex < 0) next.tabIndex = -1;
  next.focus();
}

/**
 * For a page where what is pressed often goes with what it does. Then the focus goes on to the title of the part it was
 * in, if that takes it, or to what `to` finds.
 */
export function useFocusKept(to?: () => HTMLElement | null) {
  const had = useRef<{ it: Element; part: Element | null }>(null);
  useEffect(() => {
    const keep = ({ target }: FocusEvent) => {
      if (target instanceof Element) had.current = { it: target, part: target.closest("dialog, section") };
    };
    document.addEventListener("focusin", keep);
    return () => document.removeEventListener("focusin", keep);
  }, []);
  // After each time it is drawn, because any of them can take it away.
  useEffect(() => {
    if (document.activeElement !== document.body || !had.current || had.current.it.isConnected) return;
    const { part } = had.current;
    had.current = null;
    const title = part?.isConnected ? part.querySelector<HTMLElement>(":is(h2, h3)[tabindex]") : null;
    (title ?? to?.())?.focus({ preventScroll: true });
  });
}
