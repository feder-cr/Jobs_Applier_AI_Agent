import type { ReactNode } from "react";
import { cx } from "./cx";
import { Frame } from "./public-frame";
import { Mark } from "./status";

/**
 * A page with one thing to do on it and nothing else to go to: signing in, letting an app in, linking a computer. The
 * hawk is at the side, where it stays when the app opens beside it.
 */
export function Alone({
  title,
  name,
  intro,
  children,
  wide,
  alert,
}: {
  title: string;
  /** The word of the title that somebody else chose. A short one stays in one piece. */
  name?: string;
  intro?: ReactNode;
  children: ReactNode;
  /** For a page with something to read on it. */
  wide?: boolean;
  /** What it says came up by itself, so it is read out. */
  alert?: boolean;
}) {
  const long = title.length > 40;
  const at = name && !long ? title.indexOf(name) : -1;
  return (
    <Frame>
      <main
        id="main"
        className={cx(
          // From the top and not in the middle, so that nothing moves when a line about a mistake is added. A program
          // chooses its own name, however long, and may not push what is said about it out of sight.
          "w-full px-4 pt-8 pb-12 [overflow-wrap:anywhere] sm:px-[8vw] lg:pt-[min(13svh,8rem)]",
          wide ? "max-w-[calc(44rem+16vw)]" : "max-w-[calc(29rem+16vw)]",
        )}
      >
        <div role={alert ? "alert" : undefined}>
          <h1 className={cx("display", long ? "text-d2" : "text-d1")}>
            {name && at >= 0 ? (
              <>
                {title.slice(0, at)}
                <span className="inline-block max-w-full">{name}</span>
                {title.slice(at + name.length)}
              </>
            ) : (
              title
            )}
          </h1>
          {intro && <div className="mt-3 grid max-w-[60ch] gap-1.5 leading-snug">{intro}</div>}
        </div>
        <div className="mt-7">{children}</div>
      </main>
    </Frame>
  );
}

/** A field for a code someone reads off another screen, letter by letter. It needs a `tracking` and as much on its left. */
export const BIG_CODE = "display nums h-20! px-0! text-center text-[clamp(2.5rem,11vw,3.25rem)]!";

/** The one thing that keeps someone from going on, where there is nothing else on the page. */
export function Refused({ message }: { message: string }) {
  return (
    <p role="alert" className="flex gap-3 text-bad text-lg leading-snug">
      <Mark tone="failed" />
      <span className="min-w-0">{message}</span>
    </p>
  );
}

/** Two lists: what an app or a computer may do, and what it never can. */
export function Rules({
  may,
  never,
  className = "gap-x-10 gap-y-7 sm:grid-cols-2",
}: {
  may: [title: string, lines: string[]];
  never: [title: string, lines: string[]];
  className?: string;
}) {
  return (
    <div className={cx("grid", className)}>
      {[may, never].map(([title, lines], side) => (
        <div key={title}>
          <h2 className="display text-d4">{title}</h2>
          <ul className="mt-3 grid gap-2">
            {lines.map((line) => (
              <li key={line} className="flex gap-3 leading-snug">
                <Mark tone={side === 0 ? "done" : "never"} className="mt-px stroke-ink" />
                {line}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

/** The end of such a page: the yes and the no. `careful` when only the person can know whether to say yes. */
export function Decision({
  careful,
  actions,
  children,
}: {
  careful: boolean;
  actions: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={cx("mt-6", careful ? "wait rounded px-5 py-5" : "border-rule border-t pt-5")}>
      <div className="flex max-w-[60ch] gap-3">
        {careful && <Mark tone="waiting" className="size-7" />}
        <p className="min-w-0">{children}</p>
      </div>
      <div className="mt-4 flex flex-wrap gap-3">{actions}</div>
    </div>
  );
}
