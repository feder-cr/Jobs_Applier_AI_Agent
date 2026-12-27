"use client";

import Link from "next/link";
import { usePathname, useSearchParams } from "next/navigation";
import { type ReactNode, useRef } from "react";
import type { Application } from "@/contract/schema";
import { plural, statusWords, whyNot } from "@/site/words";
import { cx } from "@/ui/cx";
import { under } from "@/ui/nav";
import { Mark, Status } from "@/ui/status";
import { When } from "@/ui/when";
import { Retry } from "./[applicationId]/retry";
import { useAsKnown, useInSight, useToGo } from "./beside";
import { pathOf } from "./frame";
import { comesByKey } from "./title";

const within = (hours: number, at: string) => Date.parse(at) - Date.now() < hours * 3_600_000;

/** One application in two lines: what it is and when, whose it is and where it stands. All of it opens it. */
export function Row({ app, className = "px-4 lg:px-5" }: { app: Application; className?: string }) {
  const isOpen = under(usePathname(), `/applications/${app.applicationId}`);
  const toGo = useToGo(app);
  const { app: known, isChecked } = useAsKnown(app);
  const row = useRef<HTMLLIElement>(null);
  useInSight(row, app.applicationId, isOpen);
  const { tone, words } = statusWords(known);
  const isWaiting = tone === "waiting" && !isChecked;
  // One that went without a review would go at once, so its own page asks for that press.
  const canRetry = app.failure?.canRetry && app.review;
  const closes = isWaiting ? app.reviewExpiresAt : null;
  return (
    <li ref={row} className={cx("scroll-mt-33 border-rule border-b lg:scroll-mt-18")}>
      <div
        className={cx(
          "relative grid min-h-15.75 grid-cols-[minmax(0,1fr)] content-center py-1.5",
          className,
          isOpen ? "lg:bg-open" : "hover:bg-hover",
        )}
      >
        <div className="flex items-center justify-between gap-4">
          <Link
            href={pathOf(app)}
            aria-current={isOpen ? "page" : undefined}
            onClick={comesByKey}
            // Under the name of its group, which holds while the rows go by.
            className="scroll-mt-14 truncate text-[1.0625rem] after:absolute after:inset-0 focus-visible:outline-none focus-visible:after:outline-2 focus-visible:after:outline-wait focus-visible:after:-outline-offset-2 lg:scroll-mt-24"
          >
            {app.title ?? app.url ?? "Application"}
          </Link>
          <span className={cx("shrink-0 text-sm", closes && within(48, closes) ? "" : "text-muted")}>
            {closes && (within(0, closes) ? "closed " : "closes in ")}
            <When at={closes ?? app.sentAt ?? app.updatedAt} ago={!!closes && within(0, closes)} className="nums" />
          </span>
        </div>
        <div className="flex items-start justify-between gap-4">
          <span className="truncate">{app.company}</span>
          <span className="flex max-w-[75%] shrink-0 flex-wrap items-center justify-end gap-x-3">
            {isChecked ? (
              <Said tone="working">Checking whether it went</Said>
            ) : app.failure ? (
              // Its group says that it was not sent, so this says why. What the person decided is no failure.
              <Said tone={app.failure.reason === "review_rejected" ? "never" : "failed"}>
                <span className="sr-only">Not sent. </span>
                {/* The smallest phone has no room for this and a button after it. */}
                <span className={cx(canRetry && "max-[22.5rem]:sr-only")}>{whyNot(app.failure.reason)}</span>
              </Said>
            ) : isWaiting ? (
              // The open form says it while it is answered, so the list does not say it a second time.
              <span aria-live="off" className="flex items-center gap-2 text-wait">
                <Mark tone="waiting" /> {toGo > 0 ? `${plural(toGo, "answer")} to go` : words}
              </span>
            ) : (
              <Status app={known} />
            )}
            {canRetry && <Retry app={app} inline />}
          </span>
        </div>
      </div>
    </li>
  );
}

const Said = ({ tone, children }: { tone: "working" | "failed" | "never"; children: ReactNode }) => (
  <span
    className={cx("inline-flex items-center gap-2 whitespace-nowrap", tone === "failed" ? "text-bad" : "text-muted")}
  >
    <Mark tone={tone} />
    <span>{children}</span>
  </span>
);

/** The rest of them, a page at a time and by month, where an application would open. */
export function AllRow({ status, count }: { status: "sent" | "failed"; count: number }) {
  const path = usePathname();
  const isFailed = useSearchParams().get("status") === "failed";
  const isOpen = path === "/applications/all" && isFailed === (status === "failed");
  return (
    <Link
      href={`/applications/all?status=${status}`}
      aria-current={isOpen ? "page" : undefined}
      onClick={comesByKey}
      className="-outline-offset-2 flex min-h-12 items-center border-rule border-b px-4 hover:bg-hover lg:px-5 lg:aria-[current=page]:bg-open"
    >
      <span className="link">Show all {count.toLocaleString("en-US")}</span>
    </Link>
  );
}
