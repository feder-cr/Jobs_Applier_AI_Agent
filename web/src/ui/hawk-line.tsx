"use client";

import { edgeOf, placeIn, Thread } from "./thread";
import { grown, weave } from "./weave";

/** How far down in its drawing the hawk has its line. */
const GROUND = 820 / 836;

/**
 * The line to the one thing that waits on a page. It grows out of the line the hawk stands on, at the side of a wide
 * screen. A phone has no side: there it goes down the edge, beginning beside `from`.
 */
export const HawkLine = ({
  from,
  to,
  on,
}: {
  from: string;
  to: string;
  /** Another one when what `to` finds is. */
  on: unknown;
}) => (
  <Thread
    holds
    on={on}
    // As thick as the hawk's.
    className="lg:[--thread-width:2px]"
    draw={(box) => {
      const [hawk, first, last] = [
        document.querySelector("aside .mascot"),
        box.querySelector(from),
        box.querySelector(to),
      ];
      if (!last) return "";
      const { left, y } = placeIn(box, last);
      const end = { x: left - 3, y };
      const { width, height, right, top } = placeIn(box, hawk ?? box);
      if (hawk && width > 0) return grown({ x: right, y: top + height * GROUND }, end);
      if (!first || first === last) return "";
      return weave({ at: edgeOf(box), from: placeIn(box, first).top, end, corner: 13 });
    }}
  />
);
