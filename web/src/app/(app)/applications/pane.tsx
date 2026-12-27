import Link from "next/link";
import type { ReactNode } from "react";
import { cx } from "@/ui/cx";
import { Waiting } from "@/ui/empty";
import { Shape } from "../shape";
import { SIDES } from "./frame";
import { Title } from "./title";

/** What is open. Beside the list it scrolls by itself, and its `foot` stays in sight under it. */
export function Pane({
  label,
  foot,
  className,
  children,
}: {
  label: string;
  foot?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section aria-label={label} className={cx("lg:flex lg:h-full lg:flex-col", className)}>
      <div className="@container [scrollbar-width:thin] lg:min-h-0 lg:flex-1 lg:scroll-py-20 lg:overflow-y-auto lg:overscroll-contain">
        {/* A phone has no list here, and this is its one way back to it. */}
        <div className={cx(SIDES, "pt-3 lg:hidden")}>
          <h1 className="sr-only">Applications</h1>
          <Link href="/applications" className="link inline-block pointer-coarse:py-2.5">
            All applications
          </Link>
        </div>
        {children}
      </div>
      {foot}
    </section>
  );
}

/** What an application is for, and beside it on a wide screen what can be done with all of it. */
export function Head({
  title,
  company,
  url,
  aside,
  children,
}: {
  title: string;
  company?: string | null;
  url?: string | null;
  aside?: ReactNode;
  children?: ReactNode;
}) {
  // Then its rule is on the line of the one beside it, as every title has it.
  const isAlone = !company && !url && !children;
  return (
    <header className={cx(SIDES, "pt-3", isAlone ? "pb-3" : "pb-5")}>
      <div className="flex items-start justify-between gap-6">
        <div className="min-w-0">
          <Title>{title}</Title>
          <p className="mt-2 flex flex-wrap gap-x-5 text-lg lg:mt-0.5 [overflow-wrap:anywhere]">
            {company && <b>{company}</b>}
            {url && (
              <a
                href={url}
                target="_blank"
                rel="noopener noreferrer"
                className="link relative pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5"
              >
                Read the job
              </a>
            )}
          </p>
        </div>
        {aside && <div className="hidden max-w-52 shrink-0 @2xl:block">{aside}</div>}
      </div>
      {children}
    </header>
  );
}

/** Where an application will be, while it is read. */
export function PaneShape() {
  return (
    <div className={cx(SIDES, "pt-14 lg:pt-4.75")}>
      <Shape className="h-9 w-72" />
      <Shape className="mt-3 mb-5 h-6 w-44" />
      <Waiting rows={7} label="Reading the application" />
    </div>
  );
}
