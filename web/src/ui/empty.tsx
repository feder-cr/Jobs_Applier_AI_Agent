import type { ReactNode } from "react";
import { Hawk } from "./brand";
import { cx } from "./cx";
import { Mark } from "./status";

/** Nothing here yet: says so, and what to do about it. */
export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="mx-auto grid max-w-lg justify-items-start gap-4 px-5 py-14">
      <Hawk className="h-28 w-auto" />
      <h2 className="display text-d3">{title}</h2>
      {children && <p className="max-w-[46ch] text-lg leading-snug">{children}</p>}
      {action && <div className="mt-2 flex flex-wrap gap-3">{action}</div>}
    </div>
  );
}

/** Something went wrong here, in the server's own words. */
export function Trouble({ message, children }: { message: string; children?: ReactNode }) {
  return (
    <div role="alert" className="sheet flex gap-3 border border-bad px-4 py-3.5">
      <Mark tone="failed" className="mt-0.5" />
      <div className="min-w-0">
        <p className="text-bad">{message}</p>
        {children && <div className="mt-1.5">{children}</div>}
      </div>
    </div>
  );
}

/** Something the person should know or do before going on. */
export function Notice({ children }: { children: ReactNode }) {
  return (
    <div className="wait flex gap-3 rounded px-4 py-3.5">
      <Mark tone="waiting" className="mt-px" />
      <div className="min-w-0">{children}</div>
    </div>
  );
}

const RULE = "border-rule border-b";

/** Holds the place of a list while it loads, or of `words`, which have no rules between them. */
export function Waiting({
  rows = 6,
  words,
  logos,
  label,
}: {
  rows?: number;
  words?: boolean;
  /** Rows of jobs, which are higher and start with a logo. */
  logos?: boolean;
  label: string;
}) {
  return (
    <div role="status">
      <span className="sr-only">{label}</span>
      {Array.from({ length: rows }, (_, row) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: identical, still rows
          key={row}
          className={cx(
            "working grid content-center gap-x-3.5 gap-y-2.5",
            logos ? "h-23 grid-cols-[2.5rem_1fr] pl-10" : "h-16",
            !words && RULE,
          )}
          aria-hidden="true"
        >
          {logos && <span className="row-span-2 size-10 self-center rounded-lg bg-open" />}
          <span className="h-3.5 w-2/5 rounded-sm bg-open" />
          <span className="h-3 w-3/5 rounded-sm bg-open" />
        </div>
      ))}
    </div>
  );
}
