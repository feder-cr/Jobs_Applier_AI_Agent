"use client";

import { type RefObject, useEffect, useRef, useState } from "react";
import { placeIn, Thread } from "@/ui/thread";
import { weave } from "@/ui/weave";
import { crossing, EDGE, intoButton } from "./string";

/** The middle of a pixel, where a thin line is sharp. Between two it would be gray, and twice as wide. */
const sharp = (at: number) => Math.floor(at) + 0.5;

/** Down the left edge of a list and through everything in it that says `data-bead`, from top to bottom. */
function through(list: Element): string {
  const stops = [...list.querySelectorAll("[data-bead]")].map((bead) => {
    const { x, y, height } = placeIn(list, bead);
    return { x: sharp(x), y, radius: height / 2 + 1 };
  });
  return weave({ at: EDGE, to: list.clientHeight, stops });
}

/** How far down the list its line goes over into the bar. */
const seam = (list: Element, bar: Element) => bar.getBoundingClientRect().top - list.getBoundingClientRect().top;

/** The rule on top of what holds a `BarLine`. A border would be outside the box the line is drawn in, and cut it. */
export const BAR_RULE = "before:absolute before:inset-x-0 before:top-0 before:h-px before:bg-rule";

/** The line through what is picked. It lies in the list and moves with it. `on` says what is picked, and where. */
export function ListLine({ on }: { on: string }) {
  return <Thread draw={through} on={on} />;
}

/**
 * The same line in the bar under the list, into the button that says `data-end`. The list scrolls and the bar does not,
 * so this looks again where the line leaves the list each time something moved.
 */
export function BarLine({
  list,
  on,
  newest,
}: {
  list: RefObject<HTMLElement | null>;
  on: string;
  /** What was picked last: from there the line runs on into the button. "" is the top of the list. */
  newest?: string;
}) {
  const here = useRef<HTMLSpanElement>(null);
  const [moves, setMoves] = useState(0);
  const draw = (bar: HTMLElement) => {
    const button = bar.querySelector("[data-end]");
    if (!list.current || !button) return "";
    const end = placeIn(bar, button);
    return intoButton(crossing(through(list.current), seam(list.current, bar)), { x: end.left, y: sharp(end.y) });
  };
  useEffect(() => {
    let frame = 0;
    const moved = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => setMoves((n) => n + 1));
    };
    // The list scrolls on a wide screen, the page on a phone. Both pass by the window on their way down.
    window.addEventListener("scroll", moved, { capture: true, passive: true });
    window.addEventListener("resize", moved);
    const size = new ResizeObserver(moved);
    if (list.current?.parentElement) size.observe(list.current.parentElement);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", moved, { capture: true });
      window.removeEventListener("resize", moved);
      size.disconnect();
    };
  }, [list]);
  useEffect(() => {
    if (newest === undefined || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const run = () => {
      const bar = here.current?.parentElement;
      const above = list.current?.querySelector<SVGPathElement>(".thread path");
      const below = bar?.querySelector<SVGPathElement>(".thread path");
      if (!list.current || !bar || !above || !below) return;
      const bead = newest && list.current.querySelector(`[data-bead="${CSS.escape(newest)}"]`);
      runOn(above, bead ? placeIn(list.current, bead).y : 0, seam(list.current, bar), 0);
      runOn(below, 0, bar.clientHeight, 220);
    };
    // The lines are measured first, and a dialog only once it is open.
    const timer = setTimeout(run, 40);
    return () => clearTimeout(timer);
  }, [newest, list]);
  return (
    <>
      <span ref={here} hidden />
      <Thread draw={draw} on={`${on} ${moves}`} />
    </>
  );
}

/** Draws a line on from one height to another, as if by hand. */
function runOn(path: SVGPathElement, from: number, to: number, delay: number) {
  const all = path.getTotalLength();
  const lengthAt = (y: number) => {
    let low = 0;
    let high = all;
    for (let i = 0; i < 14; i++) {
      const middle = (low + high) / 2;
      if (path.getPointAtLength(middle).y < y) low = middle;
      else high = middle;
    }
    return high;
  };
  // A little more than nothing at all, or the round end of the line would show before it starts.
  const strokeDasharray = `${all} ${all + 10}`;
  path.animate(
    [
      { strokeDasharray, strokeDashoffset: from > 0 ? all - lengthAt(from) : all + 4 },
      { strokeDasharray, strokeDashoffset: all - lengthAt(to) },
    ],
    { duration: 260, delay, fill: "backwards", easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" },
  );
}
