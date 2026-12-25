"use client";

import { useEffect, useEffectEvent, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { cx } from "./cx";

/** Where something is inside the box the line is drawn in. */
export function placeIn(box: Element, inner: Element) {
  const outside = box.getBoundingClientRect();
  const it = inner.getBoundingClientRect();
  const left = it.left - outside.left;
  const top = it.top - outside.top;
  return {
    left,
    top,
    right: left + it.width,
    bottom: top + it.height,
    x: left + it.width / 2,
    y: top + it.height / 2,
    width: it.width,
    height: it.height,
  };
}

/** Where a line runs that goes down the left edge of the page, for a box that starts further in. All of its width shows. */
export function edgeOf(box: Element) {
  const page = box.closest("main") ?? box;
  return 1.5 - (box.getBoundingClientRect().left - page.getBoundingClientRect().left);
}

/**
 * The line over a box, which has to be `relative`. `draw` gets the box and says the path, with `weave` and `placeIn`.
 * It is asked again when `on` changes or the box does, and may return "" for no line.
 */
export function Thread({
  draw,
  on,
  holds,
  className,
}: {
  draw: (box: HTMLElement) => string;
  /** Anything that differs when the line should run another way. */
  on?: unknown;
  /** One end of it is on something that stays while the page scrolls. */
  holds?: boolean;
  className?: string;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const [path, setPath] = useState("");
  const again = useEffectEvent(() => {
    const box = svg.current?.parentElement;
    if (box) setPath(draw(box));
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: `on` is what says that it runs another way
  useEffect(() => again(), [on]);
  useEffect(() => {
    const box = svg.current?.parentElement;
    if (!box) return;
    const watch = new ResizeObserver(() => again());
    watch.observe(box);
    document.fonts?.ready.then(() => again());
    return () => watch.disconnect();
  }, []);
  useEffect(() => {
    if (!holds) return;
    // At once, or the line would come a frame behind.
    const look = () => flushSync(() => again());
    window.addEventListener("scroll", look, { passive: true });
    return () => window.removeEventListener("scroll", look);
  }, [holds]);
  return (
    <svg ref={svg} className={cx("thread", className)} aria-hidden="true">
      {path && <path d={path} />}
    </svg>
  );
}
