import type { ReactNode } from "react";
import type { Application } from "@/contract/schema";
import { plural } from "@/site/words";
import { ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Count, Top } from "@/ui/heading";
import { LIST } from "./frame";
import { Moves } from "./moves";
import { myApplications } from "./read";
import { AllRow, Row } from "./row";

/** Every application in one column: what waits for the person, then what is on the way, sent and not sent. */
export async function List() {
  const { counts, waiting, sending, sent, failed } = await myApplications();
  const everything = [...waiting, ...sending, ...sent, ...failed];
  if (counts.waiting + counts.sending + counts.sent + counts.failed === 0) {
    return (
      <div className="px-4 lg:px-5">
        <Top title="No applications yet" />
        <p className="mb-5 max-w-[60ch]">
          Pick the jobs you want. Their forms come here to be read before anything is sent.
        </p>
        <ButtonLink look="main" href="/jobs">
          Find jobs
        </ButtonLink>
      </div>
    );
  }
  return (
    <section
      aria-label="Your applications"
      aria-live="polite"
      className={cx(LIST, "[scrollbar-width:thin] lg:overflow-y-auto lg:overscroll-contain lg:pb-6")}
    >
      <h1 className="sr-only">Applications</h1>
      <Moves states={everything.map(({ applicationId, status }) => [applicationId, status])} />
      {waiting.length > 0 ? (
        <Group count={counts.waiting} name={counts.waiting === 1 ? "waits for you" : "wait for you"} apps={waiting} big>
          <p className="px-4 py-3 text-muted text-sm leading-snug lg:px-5">
            {counts.waiting > 1 && "The one that closes first is on top. "}One that you leave is closed after a week,
            not sent and not charged.
          </p>
        </Group>
      ) : (
        <div className="px-4 pb-5 lg:px-5">
          <h2 className="display flex min-h-18 items-center text-d2">Nothing waits for you</h2>
          <p className="leading-snug">
            {counts.sending > 0
              ? `${plural(counts.sending, "application is", "applications are")} on the way. A form that is filled in comes here to be read before it is sent.`
              : "Pick more jobs, and their forms come here to be read before anything is sent."}
          </p>
          <ButtonLink href="/jobs" className="mt-3.5">
            Find jobs
          </ButtonLink>
        </div>
      )}
      <Group count={counts.sending} name="on the way" apps={sending} />
      <Group count={counts.sent} name="sent" apps={sent} all="sent" />
      <Group count={counts.failed} name="not sent, not charged" apps={failed} all="failed" />
    </section>
  );
}

function Group({
  count,
  name,
  apps,
  all,
  big,
  children,
}: {
  count: number;
  name: string;
  apps: Application[];
  /** Which list has the rest of them. */
  all?: "sent" | "failed";
  big?: boolean;
  children?: ReactNode;
}) {
  if (count === 0) return null;
  return (
    <section>
      {/* It holds while its rows go by. */}
      <h2
        className={cx(
          "sticky top-(--bar) z-10 flex border-rule border-b bg-ground px-4 lg:px-5",
          big ? "h-18.25 items-center" : "h-12 items-end pb-2.5",
        )}
      >
        <Count n={count} className={big ? "text-d2" : "text-d5"}>
          {name}
        </Count>
      </h2>
      <ul>
        {apps.map((app) => (
          <Row key={app.applicationId} app={app} />
        ))}
      </ul>
      {all && count > apps.length && <AllRow status={all} count={count} />}
      {children}
    </section>
  );
}
