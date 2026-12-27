import type { ReactNode } from "react";
import { cx } from "./cx";

/** The number that matters and what it counts, in one line: "4 wait for you". */
export function Count({ n, children, className }: { n: number | string; children: ReactNode; className?: string }) {
  return (
    <span className={cx("display nums", className ?? "text-d3")}>
      {typeof n === "number" ? n.toLocaleString("en-US") : n} {children}
    </span>
  );
}

/** A page on the edge that every page starts from. */
export function Page({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <main id="main" className={cx("frame pb-16", className)}>
      {children}
    </main>
  );
}

/** The first line of a page: its name, where every page has it, and beside it, or under it on a phone, what is said or done first. */
export function Top({ title, children }: { title: ReactNode; children?: ReactNode }) {
  return (
    <header className="flex min-h-18 flex-wrap items-center gap-x-5 py-3">
      <h1 className="display flex min-h-12 items-center text-d2 max-lg:py-1.5 [overflow-wrap:anywhere]">{title}</h1>
      {children}
    </header>
  );
}

/** The name of a part and, beside it on a wide screen, what the part holds. `Fold` has the same two columns. */
export const COLUMNS = "lg:grid lg:grid-cols-[13rem_minmax(0,60rem)] lg:gap-x-8";

/** A part of a page, under one thin rule. */
export function Part({
  title,
  hint,
  children,
  id,
}: {
  title: string;
  hint?: ReactNode;
  children: ReactNode;
  id?: string;
}) {
  return (
    <section id={id} className={cx("border-rule border-t py-6", COLUMNS)}>
      <div className="max-lg:mb-4">
        <h2 className="display text-d4">{title}</h2>
        {hint && <div className="mt-2 text-muted text-sm leading-snug">{hint}</div>}
      </div>
      <div className="min-w-0">{children}</div>
    </section>
  );
}
