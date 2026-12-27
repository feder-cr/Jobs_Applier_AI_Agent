"use client";

import Link from "next/link";
import { type ReactNode, type RefObject, useRef, useState } from "react";
import { type Account, type ApplyResult, type Job, MAX_JOBS_PER_APPLY } from "@/contract/schema";
import { applyToJobs } from "@/site/actions/applications";
import type { Refusal } from "@/site/answer";
import { placeWords, plural } from "@/site/words";
import { Button, ButtonLink } from "@/ui/button";
import { CompanyLogo } from "@/ui/company-logo";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { Trouble } from "@/ui/empty";
import { Switch } from "@/ui/field";
import { tellHawk } from "@/ui/mascot";
import { Mark } from "@/ui/status";
import { useAct } from "@/ui/use-act";
import { BAR_RULE, BarLine, ListLine } from "./picked-line";

type Result = ApplyResult["results"][number];

const MISSING: Record<string, string> = {
  resume: "your resume",
  details: "your details",
};

const listed = (words: string[]) =>
  words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;

/** The one yes: which jobs, what it costs, and whether each form is shown before it goes. Then what came of it. */
export function ApplyDialog({
  jobs,
  left,
  packsOnSale,
  missing,
  onDrop,
  onClose,
  onApplied,
}: {
  jobs: Job[];
  left: Account["applicationsLeft"] | null;
  packsOnSale: boolean;
  missing: string[];
  onDrop: (listingId: string) => void;
  onClose: () => void;
  onApplied: (results: Result[]) => void;
}) {
  const [review, setReview] = useState(true);
  const [results, setResults] = useState<Result[]>([]);
  const [problem, setProblem] = useState<Refusal | null>(null);
  const [sent, setSent] = useState(false);
  const { busy, run } = useAct();
  // One id for each group of jobs, kept for as long as the dialog is open: pressing again after a lost answer sends the
  // same request, and the server knows it by its id.
  const requests = useRef(new Map<string, string>());

  const send = async (listingIds: string[], withReview: boolean) => {
    setProblem(null);
    let started = false;
    for (let start = 0; start < listingIds.length; start += MAX_JOBS_PER_APPLY) {
      const group = listingIds.slice(start, start + MAX_JOBS_PER_APPLY);
      const name = `${withReview} ${group.join(" ")}`;
      const requestId = requests.current.get(name) ?? crypto.randomUUID();
      requests.current.set(name, requestId);
      const answer = await run(() =>
        applyToJobs({ requestId, review: withReview, jobs: group.map((listingId) => ({ listingId })) }),
      );
      if (!answer.ok) {
        setProblem(answer);
        return;
      }
      const came = answer.value.results;
      const again = new Set(came.map((one) => one.listingId));
      setResults((had) => [...had.filter((one) => !again.has(one.listingId)), ...came]);
      setSent(true);
      onApplied(came);
      // What goes out unread is on its way now, and the hawk flies once for all of it. A form comes back to be read first.
      if (!started && came.some((one) => one.ok)) {
        started = true;
        tellHawk(withReview ? "working" : "sent");
      }
    }
  };

  const [asked] = useState(jobs);
  const list = useRef<HTMLDivElement>(null);
  if (sent) {
    return (
      <Results
        jobs={asked}
        results={results}
        busy={busy}
        problem={problem}
        onSendWithoutReview={(ids) => send(ids, false)}
        onSkip={(ids) => setResults((had) => had.filter((one) => !ids.includes(one.listingId ?? "")))}
        onClose={onClose}
      />
    );
  }

  const count = plural(jobs.length, "application");
  const over = left ? jobs.length - left.total : 0;
  const later = (
    <Button look="quiet" onClick={onClose}>
      Not now
    </Button>
  );
  return (
    <Dialog
      open={jobs.length > 0}
      onClose={onClose}
      title={review ? `Prepare ${count}` : `Send ${count}`}
      wide
      actions={
        <Foot waits={missing.length > 0 || over > 0} list={list} on={`${jobs.length} ${review} ${problem?.code}`}>
          {missing.length > 0 ? (
            <>
              <Ask>{missing.length === 1 ? "One thing first" : "A few things first"}</Ask>
              <p className="mt-2 max-w-[56ch]">
                Before you can apply, AIHawk needs {listed(missing.map((part) => MISSING[part] ?? part))}.
              </p>
              <Buttons>
                <ButtonLink data-end look="main" href="/start">
                  Finish setting up
                </ButtonLink>
                {later}
              </Buttons>
            </>
          ) : left && over > 0 ? (
            <>
              <Ask>
                {left.total === 0
                  ? "You have no applications left"
                  : `You picked ${jobs.length} and have ${plural(left.total, "application")} left`}
              </Ask>
              <p className="mt-2">
                {!packsOnSale
                  ? `${left.total === 0 ? "" : `Take ${over} out. `}Packs are not on sale yet.`
                  : left.total === 0
                    ? "A pack adds more."
                    : `Take ${over} out, or get a pack.`}
              </p>
              <Buttons>
                {packsOnSale && (
                  <ButtonLink data-end look="main" href="/packs">
                    Get a pack
                  </ButtonLink>
                )}
                {later}
              </Buttons>
            </>
          ) : (
            <>
              <Switch
                checked={review}
                onChange={(event) => setReview(event.target.checked)}
                aria-describedby="what-happens"
              >
                <span className="display block text-balance text-d4">Show me every form before it goes</span>
              </Switch>
              <div id="what-happens" className="mt-2.5 grid max-w-[58ch] gap-2">
                {review ? (
                  <>
                    <p>
                      AIHawk fills in each company’s form and waits. You read it, change what you like, and send it.
                    </p>
                    <p className="text-muted">
                      Some companies’ sites save a draft while you review it. Nothing is submitted until you approve. An
                      application that fails is not charged.
                    </p>
                  </>
                ) : (
                  <>
                    <p>
                      This is your yes for {jobs.length === 1 ? "this job" : `all ${jobs.length} jobs`}. Each company
                      gets the filled form without you seeing it first.
                    </p>
                    <p className="text-muted">An application that fails is not charged.</p>
                  </>
                )}
              </div>
              {problem && (
                <div className="mt-4">
                  <Trouble message={problem.message}>
                    {problem.code === "no_applications_left" && (
                      <Link href="/packs" className="link">
                        See the packs
                      </Link>
                    )}
                  </Trouble>
                </div>
              )}
              <Buttons>
                <Button
                  data-end
                  look="main"
                  busy={busy}
                  className="max-[22.5rem]:px-3"
                  onClick={() =>
                    send(
                      jobs.map((job) => job.listingId),
                      review,
                    )
                  }
                >
                  {review ? `Prepare ${count}` : `Send ${count} now`}
                </Button>
                {later}
                {left && <Uses count={jobs.length} left={left} />}
              </Buttons>
            </>
          )}
        </Foot>
      }
    >
      <div ref={list} className="relative -mx-5 -mb-6 pb-3 sm:-mx-7">
        <ListLine on={jobs.map((job) => job.listingId).join(" ")} />
        <ul>
          {jobs.map((job) => (
            <li key={job.listingId} className="flex min-h-15 items-center gap-3 pr-3.5 sm:pr-5.5">
              <span className="grid w-5 shrink-0 place-items-center sm:w-7">
                <span data-bead className="z-3 size-2.5 rounded-full bg-thread sm:size-3" />
              </span>
              <CompanyLogo company={job.company} logo={job.logo} className="-ml-3 size-9 text-sm" />
              <span className="min-w-0 flex-1 py-2 leading-snug">
                <b className="block truncate text-[1.0625rem]">{job.title}</b>
                <span className="block truncate text-muted">
                  <span className="text-ink">{job.company}</span>
                  <span className="ml-2">{placeWords(job)}</span>
                </span>
              </span>
              {jobs.length > 1 && (
                <Button
                  look="quiet"
                  size="sm"
                  onClick={() => onDrop(job.listingId)}
                  aria-label={`Take out ${job.title} at ${job.company}`}
                >
                  Take out
                </Button>
              )}
            </li>
          ))}
        </ul>
      </div>
    </Dialog>
  );
}

const Ask = ({ children }: { children: ReactNode }) => <h3 className="display text-d4">{children}</h3>;
const Buttons = ({ children }: { children: ReactNode }) => (
  <div className="mt-5 flex flex-wrap items-center gap-x-3 gap-y-4 bg-ground [@media(max-height:30rem)]:sticky [@media(max-height:30rem)]:-bottom-6 [@media(max-height:30rem)]:py-2">
    {children}
  </div>
);

/** The foot of the dialog, where the person decides. The line of the jobs comes down into its button. */
function Foot({
  waits,
  list,
  on = "",
  children,
}: {
  /** Something stands in the way, and waits for the person. */
  waits: boolean;
  list?: RefObject<HTMLElement | null>;
  on?: string;
  children: ReactNode;
}) {
  return (
    <div
      className={cx(
        waits ? "wait" : BAR_RULE,
        "relative -mx-5 -mb-[max(1rem,env(safe-area-inset-bottom))] w-[calc(100%+2.5rem)] flex-none overflow-y-auto px-5 pt-5 pb-[max(1.25rem,env(safe-area-inset-bottom))] sm:-mx-7 sm:-mb-7 sm:w-[calc(100%+3.5rem)] sm:px-7 sm:pt-6 sm:pb-6 [@media(max-height:30rem)]:max-h-[55dvh]",
      )}
    >
      {list && <BarLine list={list} on={on} newest="" />}
      {children}
    </div>
  );
}

/** What it costs, counted out while there are few enough to see: the ones it takes stand out. */
function Uses({ count, left }: { count: number; left: Account["applicationsLeft"] }) {
  const strokes = Array.from({ length: left.total }, (_, at) => at);
  return (
    <p className="max-sm:order-first max-sm:w-full sm:ml-auto sm:text-right">
      {left.total <= 25 && (
        <svg
          viewBox={`0 0 ${left.total * 8.6 + 1} 18`}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          className="mb-1 h-4.5 w-auto sm:ml-auto"
          aria-hidden="true"
        >
          {strokes.map((at) => (
            <path key={at} d={`M${3 + at * 8.6} 15.5l3.4 -13`} opacity={at < count ? 1 : 0.28} />
          ))}
        </svg>
      )}
      Uses <b className="nums">{count}</b> of your{" "}
      {plural(left.total, left.paid === 0 ? "free application" : "application")}
    </p>
  );
}

function Results({
  jobs,
  results,
  busy,
  problem,
  onSendWithoutReview,
  onSkip,
  onClose,
}: {
  jobs: Job[];
  results: Result[];
  busy: boolean;
  problem: Refusal | null;
  onSendWithoutReview: (listingIds: string[]) => void;
  onSkip: (listingIds: string[]) => void;
  onClose: () => void;
}) {
  const started = results.filter((one) => one.ok);
  const blind = results.filter((one) => !one.ok && one.code === "not_reviewable");
  const refused = results.filter((one) => !one.ok && one.code !== "not_reviewable");
  const blindIds = blind.map((one) => one.listingId ?? "");
  const reviewed = started.filter((one) => one.ok && one.application.review);
  const rest = started.length - reviewed.length;
  const line = (result: Result) => {
    const job = jobs.find((one) => one.listingId === result.listingId);
    return (
      <li key={result.listingId ?? result.jobUrl} className="flex gap-3 border-rule border-t py-3 leading-snug">
        <Mark tone={result.ok ? "working" : result.code === "not_reviewable" ? "waiting" : "failed"} />
        <span className="min-w-0">
          <b>{job?.title}</b> <span className="text-muted">at {job?.company}</span>
          {!result.ok && result.code !== "not_reviewable" && (
            <span className="mt-0.5 block text-bad">{result.message}</span>
          )}
        </span>
      </li>
    );
  };
  return (
    <Dialog
      open
      onClose={onClose}
      title={started.length > 0 ? `${plural(started.length, "application")} on the way` : "Nothing was started"}
      wide
      actions={
        blind.length > 0 ? (
          <Foot waits>
            <Ask>
              {blind.length === 1 ? "One form cannot be shown first" : `${blind.length} forms cannot be shown first`}
            </Ask>
            <p className="mt-2 max-w-[56ch]">
              {blind.length === 1 ? "This company’s form" : "These companies’ forms"} cannot be stopped before the end.
              You can send without reading, or skip.
            </p>
            <ul className="mt-3 max-h-[24dvh] overflow-y-auto border-rule border-b">{blind.map(line)}</ul>
            {problem && (
              <div className="mt-4">
                <Trouble message={problem.message} />
              </div>
            )}
            <Buttons>
              <Button
                look="main"
                busy={busy}
                className="max-[22.5rem]:px-3"
                onClick={() => onSendWithoutReview(blindIds)}
              >
                Send {blind.length === 1 ? "it" : `these ${blind.length}`} without review
              </Button>
              <Button look="quiet" disabled={busy} onClick={() => onSkip(blindIds)}>
                Skip
              </Button>
            </Buttons>
          </Foot>
        ) : (
          <>
            {started.length > 0 && (
              <ButtonLink look="main" href="/applications">
                Go to applications
              </ButtonLink>
            )}
            <Button onClick={onClose}>Keep looking</Button>
          </>
        )
      }
    >
      {started.length > 0 && (
        <>
          <p className="mb-4 max-w-[56ch]">
            {rest === 0
              ? "Each form shows up under Applications as soon as it is filled in. Nothing is sent until you have read it."
              : reviewed.length === 0
                ? "They are being sent. You can follow them under Applications."
                : `${reviewed.length === 1 ? "One form shows" : `${reviewed.length} forms show`} up under Applications for you to read. ${rest === 1 ? "The other is" : "The others are"} being sent.`}
          </p>
          <ul className="border-rule border-b">{started.map(line)}</ul>
        </>
      )}
      {refused.length > 0 && (
        <section className={started.length > 0 ? "mt-7" : ""}>
          {started.length > 0 ? (
            <h3 className="display mb-2.5 text-d5">Not started, not charged</h3>
          ) : (
            <p className="mb-4">Nothing was charged.</p>
          )}
          <ul className="border-rule border-b">{refused.map(line)}</ul>
        </section>
      )}
      {problem && blind.length === 0 && (
        <div className="mt-4">
          <Trouble message={problem.message} />
        </div>
      )}
    </Dialog>
  );
}
