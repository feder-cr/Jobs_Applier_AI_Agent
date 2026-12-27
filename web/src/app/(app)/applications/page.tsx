import type { Metadata } from "next";
import { pathOf } from "./frame";
import { OpenFirst } from "./open-first";
import { PaneShape } from "./pane";
import { myApplications, newestFirst } from "./read";

export const metadata: Metadata = { title: "Applications" };

/** The list is in the layout. Beside it opens the first that waits, or the newest. */
export default async function ApplicationsPage() {
  const { waiting, sending, sent, failed } = await myApplications();
  const [newest] = [...sending, ...sent, ...failed].sort(newestFirst);
  const first = waiting[0] ?? newest;
  if (!first) return null;
  return (
    <>
      <OpenFirst href={pathOf(first)} />
      <PaneShape />
    </>
  );
}
