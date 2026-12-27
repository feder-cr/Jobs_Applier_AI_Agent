import type { Metadata } from "next";
import { notFound } from "next/navigation";
import type { ReactNode } from "react";
import type { ApplicationDetail } from "@/contract/schema";
import { plural, statusWords } from "@/site/words";
import { ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Trouble } from "@/ui/empty";
import { isLong } from "@/ui/review/order";
import { Mark } from "@/ui/status";
import { At } from "@/ui/when";
import { SIDES } from "../frame";
import { Head, Pane } from "../pane";
import { nameOf, oneOfMine } from "../read";
import { Questions } from "./questions";
import { Retry } from "./retry";
import { Story } from "./story";

export async function generateMetadata({ params }: PageProps<"/applications/[applicationId]">): Promise<Metadata> {
  const app = await oneOfMine((await params).applicationId);
  return { title: app.ok ? nameOf(app.value) : "Application" };
}

export default async function ApplicationPage({ params }: PageProps<"/applications/[applicationId]">) {
  const { applicationId } = await params;
  const read = await oneOfMine(applicationId);
  if (!read.ok) {
    if (read.code === "application_not_found" || read.code === "not_found") notFound();
    return (
      <Pane label="Application">
        <div className={cx(SIDES, "py-6")}>
          <Trouble message={read.message} />
        </div>
      </Pane>
    );
  }
  const app = read.value;
  const title = app.title ?? "Application";
  if (app.status === "needs_answers" && app.questions.length > 0) {
    const head = (
      <Head title={title} company={app.company} url={app.url}>
        <p className="mt-2 text-muted text-sm">
          Your resume and details do not say it. The application goes on once you answer.
        </p>
      </Head>
    );
    return (
      <Questions key={app.questions.map((question) => question.questionId).join()} app={app} head={head}>
        <Story app={app} />
      </Questions>
    );
  }
  return (
    <Pane label={title}>
      <Head title={title} company={app.company} url={app.url} />
      <Now app={app} />
      <Story app={app} />
      {app.answers.length > 0 && <Answers app={app} />}
    </Pane>
  );
}

/** Where it stands and what to do now, if anything. */
function Now({ app }: { app: ApplicationDetail }) {
  const them = app.company ?? "the company";
  if (app.status === "needs_review" || app.status === "needs_answers") {
    const isReview = app.status === "needs_review";
    return (
      <section className={cx(SIDES, "relative border-rule border-t py-5")}>
        <Mark tone="waiting" className="absolute top-4.5 left-4 size-6.5 md:left-2" />
        <h3 className="display text-d4 max-md:pl-9">{isReview ? "Ready for you to read" : `${them} asks for more`}</h3>
        <p className="mt-2 max-w-[60ch]">
          {app.questionCount > 0 && <b>{plural(app.questionCount, "answer")} to go. </b>}
          {app.reviewExpiresAt && (
            <>
              Open until <At at={app.reviewExpiresAt} />.{" "}
            </>
          )}
          {isReview && "Nothing is submitted until you approve."}
        </p>
        {isReview && (
          <ButtonLink look="main" href={`/applications/${app.applicationId}/review`} className="mt-4 min-h-12 min-w-48">
            Review
          </ButtonLink>
        )}
      </section>
    );
  }
  const says: Record<string, ReactNode> = {
    sending: app.review
      ? "It comes to you to be read before anything is submitted, unless you have approved it already."
      : "This can take a few minutes. You can close this page.",
    sent: app.confirmed
      ? `${app.company ?? "The company"} confirmed that it arrived.`
      : `No confirmation shown. Not every company’s site shows one. Look in your inbox for an email from ${them}.`,
    not_confirmed: `The company’s site stopped answering at the last step. Look in your inbox for an email from ${them}. Do not apply again: they may have it already.`,
    failed: app.failure?.message,
  };
  // Whether it was confirmed is said once, by the sentence under it.
  const { words, tone: given } = statusWords({ ...app, confirmed: null });
  const tone = app.failure?.reason === "review_rejected" ? "never" : given; // the person decided it, so nothing failed
  return (
    <section className={cx(SIDES, "relative border-rule border-t py-5")}>
      <Mark tone={tone} winged={Boolean(app.confirmed)} className="absolute top-4.5 left-4 size-6.5 md:left-2" />
      <h3 className={cx("display text-d4 max-md:pl-9", COLOR[tone])}>{words}</h3>
      <p className="mt-2 max-w-[60ch] text-pretty">{says[app.status]}</p>
      {app.failure?.canRetry && (
        <div className="mt-4">
          <Retry app={app} />
        </div>
      )}
    </section>
  );
}

const COLOR: Partial<Record<string, string>> = { done: "text-good", failed: "text-bad" };

/** The form as the company got it. */
function Answers({ app }: { app: ApplicationDetail }) {
  return (
    <section className={cx(SIDES, "border-rule border-t pt-5 pb-8")}>
      <h3 className="display mb-2 text-d5">{app.status === "failed" ? "What was filled in" : "What was sent"}</h3>
      <dl>
        {app.answers.map(({ label, value }, index) => (
          <div
            // biome-ignore lint/suspicious/noArrayIndexKey: a form can ask the same thing twice
            key={index}
            className={cx(
              "border-rule border-b py-1.5",
              !isLong(value) && "@xl:grid @xl:grid-cols-[min(17rem,40%)_minmax(0,1fr)] @xl:items-baseline @xl:gap-x-6",
            )}
          >
            <dt className="text-muted leading-snug">{label}</dt>
            <dd className="max-w-[68ch] whitespace-pre-line [overflow-wrap:anywhere]">
              {value || <span className="text-muted">Left empty</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
