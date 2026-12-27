import { cache } from "react";
import type { Application } from "@/contract/schema";
import { attempt } from "@/site/answer";
import { requirePerson } from "@/site/session";

/** How many of a kind the list has before "Show all". */
const FIRST = 12;

/** By the time that their rows show. */
export const newestFirst = (a: Application, b: Application) =>
  (b.sentAt ?? b.updatedAt).localeCompare(a.sentAt ?? a.updatedAt);

/** One application or its form, read once for the page and for the name in its tab. */
export const oneOfMine = cache(async (applicationId: string) => {
  const me = await requirePerson();
  return attempt(() => me.application(applicationId));
});
export const formOf = cache(async (applicationId: string) => {
  const me = await requirePerson();
  return attempt(() => me.review(applicationId));
});
export const nameOf = ({ title, company }: Pick<Application, "title" | "company">) =>
  [title ?? "Application", company].filter(Boolean).join(" at ");

/** What the list shows. It is read once for each request, for the list and for the page that opens the first of it. */
export const myApplications = cache(async () => {
  const me = await requirePerson();
  const [review, questions, sending, sent, unsure, failed] = await Promise.all([
    me.applications({ status: "needs_review", limit: 100 }),
    me.applications({ status: "needs_answers", limit: 100 }),
    me.applications({ status: "sending", limit: 100 }),
    me.applications({ status: "sent", limit: FIRST }),
    me.applications({ status: "not_confirmed", limit: FIRST }),
    me.applications({ status: "failed", limit: FIRST }),
  ]);
  return {
    counts: review.counts,
    // What closes first is on top.
    waiting: [...review.applications, ...questions.applications].sort((a, b) =>
      (a.reviewExpiresAt ?? "9").localeCompare(b.reviewExpiresAt ?? "9"),
    ),
    sending: sending.applications.toSorted(newestFirst),
    sent: [...sent.applications, ...unsure.applications].sort(newestFirst),
    failed: failed.applications.toSorted(newestFirst),
  };
});
