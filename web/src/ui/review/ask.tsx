import type { ReactNode } from "react";
import { cx } from "../cx";
import { Mark } from "../status";

/** Edge to edge, with the words where those of the page begin and the sign before them. */
export const ASK = "relative min-w-0 border-rule px-4 pt-4 pb-5 md:px-10";

/**
 * The name of a question that is answered here, in a row with `ASK`. It is dark while it waits, and quiet like the name of
 * any other line once it is answered.
 */
export function Ask({
  id,
  sign,
  long,
  children,
}: {
  id: string;
  /** Whether it still waits. None on a form that can no longer be sent. */
  sign?: "waiting" | "done";
  /** Set in the letters of a text, which a whole sentence is read in more easily. */
  long: boolean;
  children: ReactNode;
}) {
  return (
    <>
      {sign && <Mark tone={sign} className="absolute top-3.5 left-4 size-6.5 md:left-2" />}
      <div
        id={id}
        className={cx(
          "max-w-[60ch]",
          sign !== "waiting" && "text-muted",
          sign && "max-md:pl-9",
          long ? "leading-snug" : "display text-d4",
        )}
      >
        {children}
      </div>
    </>
  );
}
