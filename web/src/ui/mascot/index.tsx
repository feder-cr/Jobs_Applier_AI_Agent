"use client";

import { useEffect, useRef } from "react";
import { EYE } from "../art";
import { cx } from "../cx";
import { headLine, REST } from "./head";
import { live } from "./live";
import { type HawkNews, tellHawk } from "./news";

export { type HawkNews, tellHawk };

const AT_REST = headLine(REST);

/** The hawk of the sidebar, alive. It comes up out of one line that runs from edge to edge, and looks into the page.
 * `small` is the one for the bar of a phone: a thicker line, and it stands on the edge of what it is in. It is a drawing
 * for the pointer to play with, and nothing that has to be read or pressed. `still` where there is a live one already. */
export function Mascot({
  className,
  small,
  still,
  line,
}: {
  className?: string;
  small?: boolean;
  still?: boolean;
  line?: number;
}) {
  const drawing = useRef<SVGSVGElement>(null);
  useEffect(() => (drawing.current && !still ? live(drawing.current) : undefined), [still]);
  return (
    <svg
      ref={drawing}
      viewBox={small ? "50 8 1190 762" : "0 -20 1365 836"}
      className={cx(!still && "mascot cursor-pointer select-none", className)}
      aria-hidden="true"
    >
      <g
        transform="translate(1230 0) scale(-1 1)"
        fill="none"
        strokeWidth={small ? 26 : (line ?? 12)}
        strokeLinecap="round"
        strokeLinejoin="round"
        className="stroke-thread"
      >
        <g data-hawk="eye">
          <g className="stroke-none">
            <circle data-hawk="ball" className="fill-eye" cx={EYE.x} cy={EYE.y} r={EYE.ball} />
            <circle data-hawk="pupil" className="fill-pupil" cx={EYE.x - 14} cy={EYE.y} r={EYE.pupil} />
            <path data-hawk="skin" className="fill-ground" d="" />
          </g>
          <path data-hawk="edge" d="" />
        </g>
        <path data-hawk="line" d={AT_REST} />
      </g>
    </svg>
  );
}

/** For a page that the server draws: tells the hawk once it is there. */
export function HawkHears({ news }: { news: HawkNews }) {
  useEffect(() => tellHawk(news), [news]);
  return null;
}
