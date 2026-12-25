"use client";

import Link from "next/link";
import { redirect, useRouter } from "next/navigation";
import { type MouseEvent, type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { Application, Review, ReviewField } from "@/contract/schema";
import { approveReview, readApplication, readReview, rejectReview, saveReviewDraft } from "@/site/actions/applications";
import { patiently } from "@/site/answer";
import {
  type Edits,
  editList,
  editsFrom,
  isOpen,
  type Value,
  whatChanged,
  withEdit,
  withoutEdit,
} from "@/site/review-form";
import { plural, statusWords } from "@/site/words";
import { useWhenDone } from "@/ui/ai-tasks";
import { Button, ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { Notice, Trouble } from "@/ui/empty";
import { type Hint, KeyLine, useKeys } from "@/ui/keys";
import { tellHawk } from "@/ui/mascot";
import { inOrder } from "@/ui/review/order";
import { rowId, Sheet } from "@/ui/review/sheet";
import { Mark } from "@/ui/status";
import { useAct } from "@/ui/use-act";
import { useAutosave } from "@/ui/use-autosave";
import { At, When } from "@/ui/when";
import { useTellGoing, useTellToGo } from "../../beside";
import { SIDES } from "../../frame";
import { Head, Pane } from "../../pane";
import { comesByKey, TITLE } from "../../title";
import { DraftAnswers } from "./draft-answers";

const HINTS: Hint[] = [
  ["n b", "to a question"],
  ["j k", "down, up"],
  ["enter", "edit"],
  ["esc", "undo"],
  ["ctrl enter", "send"],
];

type Phase =
  | { at: "reading" }
  | { at: "sent" }
  | { at: "rejected" }
  /** The answer was lost: it may have gone. Nothing can be pressed until we know. */
  | { at: "checking" }
  /** Decided on another device, or closed. */
  | { at: "elsewhere"; app: Application };

const CHECKS = [2000, 3000, 5000, 10_000];
const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

interface DeskProps {
  /** The application as it is now, once it no longer waits. */
  became: Application | null;
  next: Application[];
  left: number | null;
  /** Whether an AI of theirs can work on this page. */
  ai: boolean;
  resumeHref?: string;
}

interface Written {
  review: Review;
  edits: Edits;
  /** When something was answered last, by the clock of this computer. */
  at: number;
  /** The readings of the page that are older than that. */
  readIds: ReadonlySet<string>;
}
/**
 * What was written on a form in this tab, by its application. Next.js may show a page that was left a moment ago as it
 * was read then, or read it before the last answer is saved. What was answered would be missing, and then written over.
 */
const written = new Map<string, Written>();
const SAVED_BY_THEN = 60_000;

function firstOf(applicationId: string, readId: string, form: Review | null): Pick<Written, "review" | "edits"> | null {
  const had = written.get(applicationId);
  if (had?.readIds.has(readId)) return had;
  if (!form) return null;
  const isNewer = had?.review.reviewId === form.reviewId && Date.now() - had.at < SAVED_BY_THEN;
  return { review: form, edits: isNewer ? had.edits : editsFrom(form.edits) };
}

/**
 * The page is read again whenever an application moves on, with a new `readId`. The form stays as it is meanwhile, under
 * the hands of the person, also when it is null because this one no longer waits: then what became of it is shown.
 */
export function ReviewDesk({
  applicationId,
  readId,
  form,
  ...rest
}: DeskProps & { applicationId: string; readId: string; form: Review | null }) {
  const [first] = useState(() => firstOf(applicationId, readId, form));
  if (!first) redirect(`/applications/${applicationId}`);
  return <Desk first={first} readId={readId} gone={form === null} {...rest} />;
}

function Desk({
  first,
  readId,
  gone,
  became,
  next,
  left,
  ai,
  resumeHref,
}: DeskProps & { first: Pick<Written, "review" | "edits">; readId: string; gone: boolean }) {
  const router = useRouter();
  const [review, setReview] = useState(first.review);
  const [edits, setEdits] = useState(first.edits);
  const [problems, setProblems] = useState<ReadonlyMap<string, string>>(new Map());
  // They stay among the questions on top, also when they are put right.
  const [returned, setReturned] = useState<ReadonlySet<string>>(new Set());
  const [phase, setPhase] = useState<Phase>({ at: "reading" });
  const [asking, setAsking] = useState<"send" | "reject" | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const [added, setAdded] = useState<ReviewField[] | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const top = useRef<HTMLDivElement>(null);
  const changed = useRef<HTMLParagraphElement>(null);
  const said = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (added) changed.current?.focus();
  }, [added]);
  const { busy, run } = useAct();
  const { applicationId, title, company } = review.application;
  const { fields, reviewId } = review;
  useEffect(() => {
    if (phase.at !== "reading") {
      written.delete(applicationId);
      return;
    }
    const had = written.get(applicationId);
    const at = edits === first.edits ? (had?.at ?? 0) : Date.now();
    written.set(applicationId, { review, edits, at, readIds: new Set([...(had?.readIds ?? []), readId]) });
  }, [applicationId, readId, first, review, edits, phase]);
  const list = editList(fields, edits);
  const saved = useAutosave(
    JSON.stringify(list),
    () => saveReviewDraft({ applicationId, reviewId, edits: list }),
    phase.at === "reading",
  );

  // In the order they are seen in, which the keys follow too.
  const { asks, rest } = inOrder(fields, returned);
  const seen = [...asks, ...rest];
  const expired = useExpired(review.expiresAt);
  // Of a form that has run out nothing waits any more.
  const open = expired ? [] : seen.filter((field) => isOpen(field, edits) || problems.has(field.fieldId));
  const name = company ?? "the company";
  const tellGoing = useTellGoing();
  useTellToGo(review.application, expired ? null : open.length, true);

  const edit = (field: ReviewField, value: Value) => {
    setEdits((had) => withEdit(had, field, value));
    setProblems((had) => new Map([...had].filter(([id]) => id !== field.fieldId)));
    setTrouble(null);
  };
  const jump = (fieldId?: string) => {
    if (!fieldId) return;
    const row = document.getElementById(rowId(fieldId));
    if (!row) return;
    const isCalm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    // Of a question taller than the screen its words have to be seen, and not its middle.
    const block = row.offsetHeight > window.innerHeight * 0.6 ? "start" : "center";
    row.scrollIntoView({ block, behavior: isCalm ? "auto" : "smooth" });
    // A line that is only to be read has nothing to press, and is walked to all the same.
    (row.querySelector<HTMLElement>("input, select, textarea, button") ?? row).focus({ preventScroll: true });
  };
  // After the dialog has closed, which first gives the focus back to the button that opened it.
  const jumpToTarget = useEffectEvent(() => jump(target ?? undefined));
  useEffect(() => {
    if (target) jumpToTarget();
    setTarget(null);
  }, [target]);
  /** The next open question after where the person is, or the first. */
  const jumpFrom = (step: 1 | -1) => {
    const here = document.activeElement?.closest("[id^=field-]")?.id;
    const at = open.findIndex((field) => rowId(field.fieldId) === here);
    const to = at === -1 ? (step === 1 ? 0 : open.length - 1) : (at + step + open.length) % open.length;
    jump(open[to]?.fieldId);
  };
  const walk = (step: 1 | -1) => {
    const here = document.activeElement?.closest("[id^=field-]")?.id;
    const at = seen.findIndex((field) => rowId(field.fieldId) === here);
    jump(seen[Math.min(seen.length - 1, Math.max(0, at + step))]?.fieldId);
  };

  const readAgain = async () => {
    const fresh = await run(() => readReview({ applicationId }));
    if (!fresh.ok) return look();
    const before = new Map(fields.map((field) => [field.fieldId, field]));
    const { added: asked } = whatChanged(fields, fresh.value.fields);
    const kept = fresh.value.fields.flatMap((field) => {
      const old = before.get(field.fieldId);
      const same = old && !asked.includes(field) && edits.has(field.fieldId);
      return same ? [[field.fieldId, edits.get(field.fieldId) ?? null] as const] : [];
    });
    setEdits(new Map([...editsFrom(fresh.value.edits), ...kept]));
    setReview(fresh.value);
    setAdded(fresh.value.reviewId === reviewId ? null : asked);
    setPhase({ at: "reading" });
    router.refresh();
    top.current?.scrollIntoView();
  };

  // Puts what their AI proposes beside the questions, and leaves alone what the person is writing.
  useWhenDone("draft_answers", async (asked) => {
    if (asked.applicationId !== applicationId) return;
    const fresh = await patiently(() => readReview({ applicationId }));
    if (!fresh?.ok) return setTrouble("Your AI has proposed answers, but they did not get here. Reload the page.");
    const drafts = new Map(fresh.value.fields.map((field) => [field.fieldId, field.draft]));
    setReview((had) => ({
      ...had,
      fields: had.fields.map((field) => ({ ...field, draft: drafts.get(field.fieldId) ?? field.draft })),
    }));
  });

  /** Reads what became of the application. True when it is decided. */
  const look = async () => {
    const app = await run(() => readApplication({ applicationId }));
    if (!app.ok || app.value.status === "needs_review") return false;
    setPhase({ at: "elsewhere", app: app.value });
    return true;
  };

  const check = async () => {
    setPhase({ at: "checking" });
    tellGoing(review.application, false);
    for (const wait of CHECKS) {
      await pause(wait);
      const app = await run(() => readApplication({ applicationId }));
      if (!app.ok || app.value.status === "needs_review") continue;
      if (app.value.status === "sending" || app.value.status === "sent") {
        tellHawk("sent");
        tellGoing(review.application, true);
        return setPhase({ at: "sent" });
      }
      tellGoing(review.application, null);
      // It ended another way, and its own page tells how. Someone who went on to another page meanwhile stays there.
      const its = `/applications/${applicationId}`;
      if (window.location.pathname.startsWith(its)) router.push(its);
      return router.refresh();
    }
    await readAgain();
    tellGoing(review.application, null);
    // The form is back, and what had the focus went with the page between. Someone who went on elsewhere stays there.
    const isLost = document.activeElement === document.body;
    flushSync(() =>
      setTrouble("The form still waits for you, so it does not look sent. You can send it again. It cannot go twice."),
    );
    if (isLost) said.current?.focus();
  };

  const send = async () => {
    setTrouble(null);
    const answer = await run(() => approveReview({ applicationId, reviewId, edits: editList(fields, edits) }));
    setAsking(null);
    if (answer.ok) {
      tellHawk("sent");
      tellGoing(review.application, true);
      return setPhase({ at: "sent" });
    }
    switch (answer.code) {
      case "form_changed":
        return readAgain();
      case "fix_answers": {
        const list = (answer.extra.problems ?? []) as { fieldId: string; message: string }[];
        setProblems(new Map(list.map((one) => [one.fieldId, one.message])));
        setReturned((had) => new Set([...had, ...list.map((one) => one.fieldId)]));
        setTrouble(answer.message);
        setTarget(list[0]?.fieldId ?? null);
        return;
      }
      case "already_deciding":
      case "not_waiting":
        if (!(await look())) setTrouble(answer.message);
        return;
      case "unknown_outcome":
      case "no_answer":
        return check();
      default:
        setTrouble(answer.message);
    }
  };
  const reject = async () => {
    const answer = await run(() => rejectReview({ applicationId, reviewId }));
    setAsking(null);
    if (answer.ok) setPhase({ at: "rejected" });
    else if (answer.code === "form_changed") await readAgain();
    else if (!(await look())) setTrouble(answer.message);
  };

  // Someone may have decided on their phone while this tab was in the back.
  const back = useEffectEvent(() => {
    if (!document.hidden && phase.at === "reading" && !busy) look();
  });
  useEffect(() => {
    const listen = () => back();
    document.addEventListener("visibilitychange", listen);
    return () => document.removeEventListener("visibilitychange", listen);
  }, []);

  // The list and the numbers at the side belong to the layouts, which only a refresh draws again.
  const isDecided = ["sent", "rejected", "elsewhere"].includes(phase.at);
  useEffect(() => {
    if (isDecided) router.refresh();
  }, [isDecided, router]);
  // The list has heard that it no longer waits, and nothing here was pressed.
  const missed = useEffectEvent(() => {
    if (phase.at === "reading" && !busy) look();
  });
  useEffect(() => {
    if (gone) missed();
  }, [gone]);

  const ready = open.length === 0 && !expired;
  const reading = phase.at === "reading";
  const ask = () => reading && (ready ? setAsking("send") : jumpFrom(1));
  // The key would be typed into the box that it goes to.
  const goes = (work: () => void) => (event: KeyboardEvent) => {
    event.preventDefault();
    work();
  };
  useKeys(
    reading
      ? {
          n: goes(() => jumpFrom(1)),
          b: goes(() => jumpFrom(-1)),
          j: goes(() => walk(1)),
          k: goes(() => walk(-1)),
          "mod+Enter": ask,
        }
      : {},
  );

  if (phase.at !== "reading") {
    return <After phase={phase} company={name} applicationId={applicationId} became={became} next={next} />;
  }

  const mine = [...edits.keys()].length;
  const aiHelp = open.length > 0 && (
    <DraftAnswers
      applicationId={applicationId}
      open={open.filter((field) => !field.draft).length}
      here={fields.some((field) => field.draft)}
      changed={added !== null}
      ai={ai}
    />
  );
  const { sentWithIt, expiresAt } = review;
  return (
    <Pane
      label={`Review your application for ${title} at ${name}`}
      className="max-lg:-mb-20"
      foot={
        <div data-foot className="@container sticky bottom-0 z-20 border-rule border-t bg-ground lg:static">
          <div className={cx(SIDES, "py-3 max-lg:pb-[max(0.75rem,env(safe-area-inset-bottom))]")}>
            {trouble && (
              <p ref={said} tabIndex={-1} role="alert" className="mb-3 flex gap-2.5 text-bad outline-none">
                <Mark tone="failed" /> {trouble}
              </p>
            )}
            {expired ? (
              <ButtonLink look="main" href={`/applications/${applicationId}`} className="min-h-12">
                Start it again
              </ButtonLink>
            ) : (
              <div className="flex items-center gap-4 sm:gap-5">
                {open.length > 0 ? (
                  <Button look="main" onClick={() => jumpFrom(1)} className="min-h-12 max-sm:flex-1 @2xl:min-w-48">
                    Next question
                  </Button>
                ) : (
                  <Button
                    look="main"
                    onClick={ask}
                    disabled={!ready || busy}
                    busy={busy}
                    className="min-h-12 max-sm:flex-1 @2xl:min-w-48"
                  >
                    Send application
                  </Button>
                )}
                <p className="min-w-0 leading-snug" aria-live="polite">
                  <span className={cx("flex items-center gap-2 whitespace-nowrap", open.length > 0 && "text-wait")}>
                    <Mark tone={open.length > 0 ? "waiting" : "done"} className="hidden @lg:block" />
                    {open.length > 0 ? `${plural(open.length, "answer")} to go` : "All answered"}
                  </span>
                  <span className={cx("block text-sm", saved.why ? "" : "text-muted")}>
                    {saved.why ? `${saved.state}. ${saved.why}` : saved.state}
                    {!saved.why && next.length > 0 && (
                      <span className="hidden @2xl:inline">
                        {saved.state && ". "}
                        {plural(next.length, "more form")} after this
                      </span>
                    )}
                  </span>
                </p>
                <Button
                  look="quiet"
                  onClick={() => setAsking("reject")}
                  disabled={busy}
                  className="ml-auto @max-xl:hidden"
                >
                  Don’t send
                </Button>
              </div>
            )}
          </div>
        </div>
      }
    >
      <div ref={top}>
        <Head title={title ?? "Application"} company={name} url={review.application.url} aside={aiHelp}>
          <p className="mt-2 text-muted text-sm [overflow-wrap:anywhere]">
            Goes with {sentWithIt.resumeFileName}
            {sentWithIt.tailored && ", made for this job"}. Waits until <At at={expiresAt} />.
          </p>
        </Head>
      </div>
      {(added || expired) && (
        <div className={cx(SIDES, "grid gap-3 pb-5")}>
          {added && (
            <Notice>
              <p ref={changed} tabIndex={-1} className="outline-none">
                The company changed its form while you were reading
              </p>
              <p className="mt-0.5">
                Nothing was sent. Your answers to the same questions are kept
                {added.length > 0
                  ? `, and ${plural(added.length, "question")} ${added.length === 1 ? "is" : "are"} new:`
                  : "."}
              </p>
              <ul className="mt-1">
                {added.map((field) => (
                  <li key={field.fieldId}>
                    <button type="button" onClick={() => jump(field.fieldId)} className="link text-left">
                      {field.label}
                    </button>
                  </li>
                ))}
              </ul>
            </Notice>
          )}
          {expired && <Trouble message="This form has expired. It was not sent and not charged." />}
        </div>
      )}
      <Sheet
        fields={fields}
        edits={edits}
        problems={problems}
        returned={returned}
        closed={expired}
        onEdit={edit}
        onUndo={(field) => setEdits((had) => withoutEdit(had, field.fieldId))}
        resumeHref={resumeHref}
        help={aiHelp && <div className={cx(SIDES, "border-rule border-b py-4 empty:hidden @2xl:hidden")}>{aiHelp}</div>}
      />
      <Along review={review}>
        {!expired && (
          <Button look="quiet" onClick={() => setAsking("reject")} disabled={busy} className="-ml-1.5 @xl:hidden">
            Don’t send
          </Button>
        )}
      </Along>

      <Dialog
        open={asking === "send"}
        onClose={() => setAsking(null)}
        title={`Send to ${name}?`}
        actions={
          <>
            <Button look="main" onClick={send} busy={busy} data-start>
              Send application
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)} disabled={busy}>
              Keep reading
            </Button>
          </>
        }
      >
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-1.5 [overflow-wrap:anywhere]">
          <dt className="text-muted">Job</dt>
          <dd>{title}</dd>
          <dt className="text-muted">Form</dt>
          <dd>
            {plural(fields.length, "line")}
            {mine > 0 && `, ${mine} answered by you`}
          </dd>
          <dt className="text-muted">Resume</dt>
          <dd className="[overflow-wrap:anywhere]">
            {review.sentWithIt.resumeFileName}
            {review.sentWithIt.tailored && ", made for this job"}
          </dd>
          <dt className="text-muted">Replies go to</dt>
          <dd className="[overflow-wrap:anywhere]">{review.sentWithIt.email}</dd>
        </dl>
        <p className="mt-4 text-muted">
          This cannot be taken back. It uses one application{left !== null && `, and you have ${left} more`}. If it
          fails, it is not charged.
        </p>
      </Dialog>
      <Dialog
        open={asking === "reject"}
        onClose={() => setAsking(null)}
        title="Don’t send this one?"
        actions={
          <>
            <Button look="danger" onClick={reject} busy={busy}>
              Don’t send it
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)} disabled={busy}>
              Keep reading
            </Button>
          </>
        }
      >
        <p>
          The application to {name} ends here, and it is not charged. If their site kept a draft, it stays there without
          being submitted.
        </p>
      </Dialog>
      <KeyLine hints={HINTS} />
    </Pane>
  );
}

/** What goes with the form and has no line in it, and until when it waits. The end of the form. */
function Along({ review, children }: { review: Review; children: ReactNode }) {
  const { name, email, phone, place } = review.sentWithIt;
  return (
    <section className={cx(SIDES, "pb-8")}>
      <h3 className="display text-d5">Your details go along with it</h3>
      <p className="mt-2 [overflow-wrap:anywhere]">{[name, email, phone, place].filter(Boolean).join(", ")}</p>
      <p className="mt-2 max-w-[68ch] text-muted text-sm">
        The form was filled in <When at={review.application.updatedAt} ago />, and waits for you until{" "}
        <At at={review.expiresAt} />. After that it is closed, not sent and not charged. Some companies’ sites save a
        draft while you review it. Nothing is submitted until you approve.
      </p>
      {children}
    </section>
  );
}

/** What the person sees once this form is off their desk: what happened, and the next one. */
function After({
  phase,
  company,
  applicationId,
  became,
  next,
}: {
  phase: Exclude<Phase, { at: "reading" }>;
  company: string;
  applicationId: string;
  became: Application | null;
  next: Application[];
}) {
  const router = useRouter();
  const main = useRef<HTMLButtonElement>(null);
  const following = next[0];
  // biome-ignore lint/correctness/useExhaustiveDependencies: the focus moves once for each outcome
  useEffect(() => main.current?.focus(), [phase.at]);
  if (phase.at === "checking") {
    return (
      <Pane label="Checking whether it went">
        <div data-after role="status" className={cx(SIDES, "pt-3")}>
          <h2 className={cx(TITLE, "text-d2")}>Checking whether it went</h2>
          <p className="mt-3 flex max-w-[60ch] gap-3">
            <Mark tone="working" className="text-ink" />
            The answer from {company} got lost on the way. We are looking at what happened, and nothing is sent twice.
          </p>
        </div>
      </Pane>
    );
  }
  const words = {
    sent:
      became && became.status !== "sending"
        ? { title: became.status === "sent" ? `Sent to ${company}` : statusWords(became).words, text: "" }
        : {
            title: `On its way to ${company}`,
            text: "It is being sent now. It stays in your applications, with what was sent. If it fails, it is not charged.",
          },
    rejected: { title: "Not sent", text: `Nothing went to ${company}, and it is not charged.` },
    elsewhere: {
      title: "This one is already decided",
      text:
        phase.at === "elsewhere"
          ? `It was handled on another device or in another tab. It now says: ${statusWords(phase.app).words.toLowerCase()}.`
          : "",
    },
  }[phase.at];
  const go = (href: string) => (event: MouseEvent) => {
    comesByKey(event);
    router.push(href);
  };
  return (
    <Pane label={words.title}>
      <div data-after aria-live="polite" className={cx(SIDES, "pt-3 pb-7")}>
        <h2 className={cx(TITLE, "text-d2")}>{words.title}</h2>
        {words.text ? (
          <p className="mt-3 max-w-[60ch]">{words.text}</p>
        ) : (
          <Link href={`/applications/${applicationId}`} onClick={comesByKey} className="link mt-3 inline-block">
            {became?.status === "sent" ? "See what was sent" : "See what happened"}
          </Link>
        )}
      </div>
      {following ? (
        <section className={cx(SIDES, "relative border-rule border-t py-5")}>
          <Mark tone="waiting" className="absolute top-4.5 left-4 size-6.5 md:left-2" />
          <h3 className="display text-d4 max-md:pl-9">{plural(next.length, "more form")} to review</h3>
          <p className="mt-2 [overflow-wrap:anywhere]">
            <b>{following.title ?? "Application"}</b>
            {following.company && ` at ${following.company}`}
            {following.reviewExpiresAt && (
              <>
                ,{" "}
                <span className="whitespace-nowrap">
                  closes in <When at={following.reviewExpiresAt} />
                </span>
              </>
            )}
          </p>
          <Button
            ref={main}
            look="main"
            onClick={go(`/applications/${following.applicationId}/review`)}
            className="mt-4 min-h-12 min-w-48"
          >
            Read it
          </Button>
        </section>
      ) : (
        <div className={SIDES}>
          <Button ref={main} look="main" onClick={go("/jobs")}>
            Find jobs
          </Button>
        </div>
      )}
    </Pane>
  );
}

function useExpired(at: string): boolean {
  const [expired, setExpired] = useState(false);
  useEffect(() => {
    const look = () => setExpired(Date.parse(at) <= Date.now());
    look();
    const timer = setInterval(look, 30_000);
    return () => clearInterval(timer);
  }, [at]);
  return expired;
}
