import type { ReactNode } from "react";
import type { ApplicationDetail } from "@/contract/schema";
import type { Tone } from "@/site/words";
import { cx } from "@/ui/cx";
import { Mark } from "@/ui/status";
import { At } from "@/ui/when";
import { SIDES } from "../frame";

/** What happened to the application, one step after the other, and what it cost. */
export function Story({ app }: { app: ApplicationDetail }) {
  const name = app.company ?? "The company";
  return (
    <section className={cx(SIDES, "border-rule border-t py-5")}>
      <h3 className="display text-d5">What happened</h3>
      <ol className="mt-3">
        <Step tone="done" title={app.review ? "You asked for it to be prepared" : "You sent it without a review"}>
          <At at={app.createdAt} />
        </Step>
        {app.status === "sending" && <Step tone="working" title={app.review ? "Working on the form" : "Sending"} />}
        {app.status === "needs_review" && (
          <Step tone="waiting" title="The form is filled in">
            <At at={app.updatedAt} />
          </Step>
        )}
        {app.status === "needs_answers" && (
          <Step tone="waiting" title={`${name} asks for more`}>
            <At at={app.updatedAt} />
          </Step>
        )}
        {app.status === "sent" && (
          <Step tone="done" title="Sent">
            {app.sentAt && <At at={app.sentAt} />}
          </Step>
        )}
        {app.status === "not_confirmed" && (
          <Step tone="unsure" title="It may have arrived">
            <At at={app.updatedAt} />
          </Step>
        )}
        {app.status === "failed" && (
          <Step tone="failed" title="Not sent">
            <At at={app.updatedAt} />
          </Step>
        )}
      </ol>
      {app.charged !== null && (
        <p className="mt-3 text-muted text-sm">{app.charged ? "It used one application" : "Not charged"}</p>
      )}
    </section>
  );
}

function Step({ tone, title, children }: { tone: Tone; title: string; children?: ReactNode }) {
  return (
    <li className="flex gap-3 py-1">
      <Mark tone={tone} className="mt-px text-ink" />
      <p className="min-w-0">
        <span className="mr-4">{title}</span>
        {children && <span className="inline-block text-muted">{children}</span>}
      </p>
    </li>
  );
}
