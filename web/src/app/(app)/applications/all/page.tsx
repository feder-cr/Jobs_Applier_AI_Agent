import type { Metadata } from "next";
import { type Application, applicationListInput } from "@/contract/schema";
import { requirePerson } from "@/site/session";
import { ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { SIDES } from "../frame";
import { Head, Pane } from "../pane";
import { Row } from "../row";

export const metadata: Metadata = { title: "All applications" };

/** One long list, a page at a time, under the month each was sent in. */
export default async function AllApplicationsPage({ searchParams }: PageProps<"/applications/all">) {
  const me = await requirePerson();
  const { status: asked, cursor } = applicationListInput.catch({}).parse(await searchParams);
  const isFailed = asked === "failed";
  // There are two such lists. Any other address gets the one that its headline would count.
  const status = isFailed ? "failed" : "sent";
  const [page, unsure] = await Promise.all([
    me.applications({ status, cursor, limit: 50 }),
    // The number on top counts these too. They are few, and the ones to look at.
    !isFailed && !cursor ? me.applications({ status: "not_confirmed", limit: 100 }) : null,
  ]);
  const count = isFailed ? page.counts.failed : page.counts.sent;
  const title = `${count.toLocaleString("en-US")} ${isFailed ? "not sent, not charged" : "sent"}`;
  return (
    <Pane label={title} key={`${status}${cursor}`}>
      <Head title={title} />
      {unsure && unsure.applications.length > 0 && <Group name="May have arrived" apps={unsure.applications} />}
      {byMonth(page.applications).map(({ month, apps }) => (
        // The list is not strictly by the day it was sent, so a month can come twice.
        <Group key={apps[0]?.applicationId} name={month} apps={apps} />
      ))}
      <div className={cx(SIDES, "py-5")}>
        {page.nextCursor && (
          <ButtonLink href={`/applications/all?${new URLSearchParams({ status, cursor: page.nextCursor })}`}>
            Older
          </ButtonLink>
        )}
      </div>
    </Pane>
  );
}

function Group({ name, apps }: { name: string; apps: Application[] }) {
  return (
    // The rows have a rule under them, and the title over the first has none.
    <section className="border-rule first-of-type:border-t">
      <h3 className={cx(SIDES, "border-rule border-b pt-5 pb-2")}>{name}</h3>
      <ul>
        {apps.map((app) => (
          <Row key={app.applicationId} app={app} className={SIDES} />
        ))}
      </ul>
    </section>
  );
}

/** The list as it comes, cut where the month changes. */
function byMonth(apps: Application[]): { month: string; apps: Application[] }[] {
  const months: { month: string; apps: Application[] }[] = [];
  for (const app of apps) {
    const month = new Date(app.sentAt ?? app.updatedAt).toLocaleDateString("en-US", {
      month: "long",
      year: "numeric",
      timeZone: "UTC",
    });
    const last = months.at(-1);
    if (last?.month === month) last.apps.push(app);
    else months.push({ month, apps: [app] });
  }
  return months;
}
