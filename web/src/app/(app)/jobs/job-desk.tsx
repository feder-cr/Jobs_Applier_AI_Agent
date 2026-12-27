"use client";

import { useRouter } from "next/navigation";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useOptimistic,
  useRef,
  useState,
  useTransition,
} from "react";
import { flushSync } from "react-dom";
import type { handOff } from "@/ai-tasks/links";
import type { Account, ApplyResult, Job, JobDetail, JobPage } from "@/contract/schema";
import { saveSearch } from "@/site/actions/profile";
import { type Answer, patiently, readJson, refusal } from "@/site/answer";
import { NO_FILTERS, type Wanted, writeSearch } from "@/site/job-search";
import { plural } from "@/site/words";
import { useWhenDone } from "@/ui/ai-tasks";
import { Button, ButtonLink } from "@/ui/button";
import { CompanyLogo } from "@/ui/company-logo";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { Trouble } from "@/ui/empty";
import { FieldError } from "@/ui/field";
import { useFocusKept } from "@/ui/hand-focus";
import { type Hint, KeyLine, useKeys } from "@/ui/keys";
import { tellHawk } from "@/ui/mascot";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { ApplyDialog } from "./apply-dialog";
import { countFilters, Filters, goToTitles, MoreFilters } from "./filters";
import { JobActions, JobDetails } from "./job-details";
import { JobRow } from "./job-row";
import { BAR_RULE, BarLine, ListLine } from "./picked-line";
import { ScoreJobs, useScoring } from "./score-jobs";

const HINTS: Hint[] = [
  ["j k", "next, previous"],
  ["space", "pick"],
  ["enter", "read"],
  ["p", "prepare"],
  ["o", "company’s page"],
  ["/", "titles"],
];

const isWide = () => window.matchMedia("(min-width: 1024px)").matches;
/** The address of the page with the job in it that is open over the list of a phone, or without one. */
const addressWith = (listingId: string | null) => {
  const address = new URL(window.location.href);
  if (listingId) address.searchParams.set("job", listingId);
  else address.searchParams.delete("job");
  return address;
};
const rowOf = (listingId: string) => document.querySelector<HTMLElement>(`[data-job="${CSS.escape(listingId)}"]`);

export function JobDesk({
  wanted,
  saved,
  found,
  left,
  packsOnSale,
  missing,
  ai,
  claude,
}: {
  wanted: Wanted;
  saved: Wanted;
  found: Answer<JobPage>;
  left: Account["applicationsLeft"] | null;
  packsOnSale: boolean;
  missing: string[];
  /** Whether an AI of theirs can work on this page. */
  ai: boolean;
  claude: ReturnType<typeof handOff>;
}) {
  const router = useRouter();
  const say = useSay();
  const { run } = useAct();
  const [searching, startSearch] = useTransition();
  const hasFound = found.ok && found.value.jobs.length > 0;
  useEffect(() => {
    if (searching) tellHawk("working");
    else if (hasFound) tellHawk("found");
  }, [searching, hasFound]);
  const address = writeSearch(wanted).toString();
  const later = useLaterPages(address, found.ok ? found.value.nextCursor : null);

  const [applied, setApplied] = useState(new Map<string, Job["application"]>());
  const [read, setRead] = useState<Read>(new Map());
  const jobs = useMemo(() => {
    const all = new Map<string, Job>();
    for (const job of [...(found.ok ? found.value.jobs : []), ...later.jobs]) {
      if (!all.has(job.listingId))
        all.set(job.listingId, {
          ...job,
          application: applied.get(job.listingId) ?? job.application,
          score: job.score ?? scoreIn(read.get(job.listingId)),
        });
    }
    return [...all.values()];
  }, [found, later.jobs, applied, read]);

  const [openId, setOpenId] = useState<string | null>(null);
  const [sheet, setSheet] = useState(false);
  /** The list is one step back in the history. The history knows it as well, until Next.js reads the page again. */
  const overList = useRef(false);
  const [picked, setPicked] = useState(new Map<string, Job>());
  const [newest, setNewest] = useState<string>();
  const [applying, setApplying] = useState<Job[] | null>(null);
  const open = jobs.find((job) => job.listingId === openId) ?? jobs[0] ?? null;
  const keepRead = useCallback(
    (listingId: string, answer: Answer<JobDetail>) => setRead((had) => new Map(had).set(listingId, answer)),
    [],
  );
  const detail = useDetail(open?.listingId ?? null, read, keepRead);

  // Their AI is done with these jobs, so what is known of them is out of date. Until it is here, nobody pays for more.
  const [landing, setLanding] = useState(0);
  const readAgain = async (listingIds: string[]) => {
    setLanding((n) => n + 1);
    await Promise.all(
      listingIds.map(async (listingId) => {
        const answer = await patiently(() => readJson<JobDetail>(jobPath(listingId)));
        if (answer?.ok) keepRead(listingId, answer);
      }),
    );
    setLanding((n) => n - 1);
  };
  const scoring = useScoring();
  useWhenDone("score_jobs", ({ listingIds }) => readAgain(listingIds));
  useWhenDone("tailor_resume", ({ listingId }) => readAgain([listingId]));

  // The boxes show at once what was asked for: the address, and with it `wanted`, follows only with the new jobs.
  const [asking, ask] = useOptimistic(wanted);
  // Two changes can come before the page is drawn again, and the second one keeps the first.
  const asked = useRef(wanted);
  useLayoutEffect(() => {
    asked.current = asking;
  }, [asking]);
  const change = (part: Partial<Wanted>) => {
    const next = { ...asked.current, ...part };
    asked.current = next;
    startSearch(() => {
      ask(next);
      router.replace(`/jobs?${writeSearch(next)}`, { scroll: false });
    });
  };
  const keep = async (search: Wanted) => {
    const answer = await run(() => saveSearch(search));
    say(answer.ok ? "Kept. The page opens with this search." : answer.message, { bad: !answer.ok });
    if (answer.ok) router.refresh();
  };
  const pick = (job: Job) => {
    if (job.application) return;
    setNewest(picked.has(job.listingId) ? undefined : job.listingId);
    setPicked((had) => {
      const next = new Map(had);
      if (!next.delete(job.listingId)) next.set(job.listingId, job);
      return next;
    });
  };
  const clear = () => {
    setPicked(new Map());
    setNewest(undefined);
  };
  const drop = (listingId: string) => {
    setPicked((had) => new Map([...had].filter(([id]) => id !== listingId)));
    setApplying((had) => had?.filter((job) => job.listingId !== listingId) ?? null);
  };
  const show = (job: Job, byKeyboard: boolean) => {
    // Drawn at once: another job is another title, and the one before it would take the focus away with it.
    flushSync(() => setOpenId(job.listingId));
    if (!isWide()) {
      setSheet(true);
      overList.current = true;
      window.history.pushState({ overList: true }, "", addressWith(job.listingId));
    } else if (byKeyboard) document.getElementById("job-title")?.focus();
  };
  const closeSheet = () => {
    if (!sheet) return;
    setSheet(false);
    // Opened by a link, it has no list under it in the history to go back to.
    if (overList.current) window.history.back();
    else window.history.replaceState(null, "", addressWith(null));
  };
  // On a phone the address says which job is open over the list, so that Back closes it. Forward, a reload and a link
  // with a job in it open that one, if it is in the list. On a wide screen it opens beside the list.
  const follow = useEffectEvent(() => {
    const { pathname, searchParams } = new URL(window.location.href);
    const named = pathname === "/jobs" && jobs.find((job) => job.listingId === searchParams.get("job"));
    if (named) setOpenId(named.listingId);
    overList.current = Boolean(window.history.state?.overList);
    setSheet(Boolean(named) && !isWide());
  });
  useEffect(() => {
    follow();
    const moved = () => follow();
    window.addEventListener("popstate", moved);
    return () => window.removeEventListener("popstate", moved);
  }, []);
  const move = (step: number) => {
    const here = document.activeElement?.getAttribute("data-job") ?? open?.listingId;
    const at = jobs.findIndex((job) => job.listingId === here);
    const next = jobs[Math.min(jobs.length - 1, Math.max(0, at + step))];
    if (!next) return;
    setOpenId(next.listingId);
    const row = rowOf(next.listingId);
    row?.focus({ preventScroll: true });
    row?.parentElement?.scrollIntoView({ block: "nearest" });
  };
  const prepare = () => {
    if (picked.size > 0) setApplying([...picked.values()]);
    else if (open && !open.application) setApplying([open]);
  };
  const onApplied = (results: ApplyResult["results"]) => {
    const started = results.flatMap((one) =>
      one.ok && one.listingId ? [[one.listingId, one.application] as const] : [],
    );
    setApplied((had) => new Map([...had, ...started]));
    setPicked((had) => new Map([...had].filter(([id]) => !results.some((one) => one.listingId === id && one.ok))));
    router.refresh();
  };

  // Space and the arrows keep their own meaning on a control that uses them.
  const onRow = (event: KeyboardEvent) =>
    event.target instanceof HTMLElement &&
    (event.target === document.body || event.target.matches("[data-job], #job-title"));
  const arrow = (step: number) => (event: KeyboardEvent) => {
    if (!onRow(event)) return;
    event.preventDefault();
    move(step);
  };
  useKeys({
    j: () => move(1),
    k: () => move(-1),
    ArrowDown: arrow(1),
    ArrowUp: arrow(-1),
    " ": (event) => {
      if (!open || !onRow(event)) return;
      event.preventDefault();
      pick(open);
    },
    p: prepare,
    o: () => open && window.open(open.url, "_blank", "noopener,noreferrer"),
    "/": (event) => {
      event.preventDefault();
      goToTitles();
    },
  });

  useFocusKept(() => (open ? rowOf(open.listingId) : null));

  // The bar comes up over the foot of the list, where the job may be that was just picked.
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (newest) rowOf(newest)?.parentElement?.scrollIntoView({ block: "nearest" });
  }, [newest]);
  const line = jobs.flatMap((job, at) => (picked.has(job.listingId) ? [at] : [])).join(" ");

  const search = { wanted: asking, onChange: change, saved, onSave: keep };
  const unknown = found.ok ? found.value.unknownPlaces : [];
  const more = later.cursor !== null;
  const noResume = missing.includes("resume");
  const about = open && {
    job: open,
    ai,
    noResume,
    detail: detail.job,
    problem: detail.problem,
  };
  const actions = open && (
    <JobActions
      job={open}
      picked={picked.has(open.listingId)}
      anyPicked={picked.size > 0}
      onPick={() => pick(open)}
      onPrepare={() => {
        closeSheet();
        setApplying([open]);
      }}
    />
  );
  // Under a list the button starts where the words of the rows do, and the line comes into it from the side.
  const bar = picked.size > 0 && (
    <div
      className={cx(
        "flex items-center gap-1.5 bg-ground",
        jobs.length > 0 &&
          cx(
            BAR_RULE,
            "sticky bottom-[calc(3.5rem+max(0.25rem,env(safe-area-inset-bottom)))] z-10 py-3 pr-1 pl-14 max-[22.5rem]:pl-9 lg:bottom-0",
          ),
      )}
    >
      <BarLine list={list} on={line} newest={newest} />
      <Button data-end look="main" onClick={prepare} className="max-lg:flex-1 max-[22.5rem]:px-3">
        Prepare {plural(picked.size, "application")}
      </Button>
      <Button look="quiet" onClick={clear} className="px-3">
        Clear
      </Button>
    </div>
  );
  return (
    // The shell keeps a little more room at the foot of a phone than its tabs take. The list ends right on them.
    <main
      id="main"
      className="flex flex-col max-lg:-mb-[calc(1.5rem-max(0.25rem,env(safe-area-inset-bottom)))] max-lg:min-h-[calc(100dvh-var(--bar)-5rem)] lg:h-[calc(100dvh-var(--bar))]"
    >
      {/* One line that stays while the list comes and goes, or its words would not be read out. */}
      <p role="status" className="sr-only">
        {searching
          ? "Looking"
          : jobs.length > 0
            ? `${jobs.length}${more ? "+" : ""} ${jobs.length === 1 ? "job" : "jobs"}`
            : found.ok
              ? "No job fits all of this"
              : "This search did not work"}
      </p>
      <div className="flex min-h-18.25 items-center gap-4 border-rule border-b px-4 lg:gap-5 lg:px-5">
        <h1 className={cx("display shrink-0 text-d2", searching && "working")}>
          {searching
            ? "Looking"
            : jobs.length > 0
              ? `${jobs.length}${more ? "+" : ""} ${jobs.length === 1 ? "job" : "jobs"}`
              : "Jobs"}
        </h1>
        <Filters {...search} />
      </div>
      <div className={cx("border-rule border-b px-4 lg:px-5", jobs.length === 0 && "max-lg:hidden")}>
        <MoreFilters {...search}>
          {jobs.length > 0 && (
            <ScoreJobs jobs={jobs} ai={ai} landing={landing > 0} noResume={noResume} claude={claude} />
          )}
        </MoreFilters>
        {jobs.length > 0 && <Unknown places={unknown} className="pb-3" />}
      </div>
      {jobs.length === 0 ? (
        <NoJobs
          wanted={wanted}
          onChange={change}
          unknown={unknown}
          searching={searching}
          problem={found.ok ? null : found.message}
          noResume={noResume}
          onRetry={() => startSearch(() => router.refresh())}
          more={more ? { busy: later.busy, problem: later.problem, tried: later.tried, load: later.load } : null}
          bar={bar}
        />
      ) : (
        <div
          aria-busy={searching}
          className="lg:grid lg:min-h-0 lg:flex-1 lg:grid-cols-[clamp(23rem,34vw,32rem)_minmax(0,1fr)]"
        >
          <section aria-label="Jobs found" className="flex min-h-0 flex-col border-rule lg:overflow-hidden lg:border-r">
            <div className="[scrollbar-width:thin] lg:min-h-0 lg:flex-1 lg:overflow-y-auto">
              <div ref={list} className={cx("relative lg:min-h-full", searching && "opacity-40")}>
                {picked.size > 0 && <ListLine on={line} />}
                <ul>
                  {jobs.map((job) => (
                    <JobRow
                      key={job.listingId}
                      job={job}
                      open={job.listingId === open?.listingId}
                      picked={picked.has(job.listingId)}
                      scoring={scoring.has(job.listingId)}
                      onOpen={(byKeyboard) => show(job, byKeyboard)}
                      onPick={() => pick(job)}
                    />
                  ))}
                </ul>
                {more && (
                  <div className="grid justify-items-center gap-2 p-5">
                    <Button busy={later.busy} onClick={later.load}>
                      Show more jobs
                    </Button>
                    {later.problem && <p className="text-bad">{later.problem}</p>}
                  </div>
                )}
              </div>
            </div>
            <p role="status" className="sr-only">
              {picked.size > 0 && `${picked.size} picked`}
            </p>
            {bar}
          </section>
          <section
            key={open?.listingId}
            aria-label="Job"
            className="hidden overflow-y-auto px-10 pt-5 pb-12 [scrollbar-width:thin] lg:block"
          >
            {about && <JobDetails {...about} actions={actions} />}
          </section>
        </div>
      )}
      <Dialog
        open={sheet && Boolean(open)}
        onClose={closeSheet}
        title={
          open && (
            <span className="flex items-center gap-3 font-sans text-lg tracking-normal">
              <CompanyLogo company={open.company} logo={open.logo} />
              <span className="min-w-0 truncate">{open.company}</span>
            </span>
          )
        }
        actions={<div className="w-full">{actions}</div>}
        sheet
        wide
      >
        {about && <JobDetails {...about} />}
      </Dialog>
      {applying && applying.length > 0 && (
        <ApplyDialog
          jobs={applying}
          left={left}
          packsOnSale={packsOnSale}
          missing={missing}
          onDrop={drop}
          onClose={() => setApplying(null)}
          onApplied={onApplied}
        />
      )}
      <KeyLine hints={HINTS} />
    </main>
  );
}

function Unknown({ places, className }: { places: string[]; className?: string }) {
  if (places.length === 0) return null;
  return (
    <div className={className}>
      <FieldError>No place here is called {places.join(" or ")}. Try a city, a state or a country.</FieldError>
    </div>
  );
}

/** Nothing to compare: says so, with what to change about the search. */
function NoJobs({
  wanted,
  onChange,
  unknown,
  searching,
  problem,
  noResume,
  onRetry,
  more,
  bar,
}: {
  wanted: Wanted;
  onChange: (part: Partial<Wanted>) => void;
  unknown: string[];
  searching: boolean;
  /** The search was refused, in the words of the server. */
  problem: string | null;
  noResume: boolean;
  onRetry: () => void;
  /** The search is not at its end: what it read so far had nothing that fits every filter. */
  more: { busy: boolean; problem: string | null; tried: boolean; load: () => void } | null;
  /** What was picked in another search and can still be prepared. */
  bar: ReactNode;
}) {
  const days = wanted.postedWithinDays < 30;
  const filters = countFilters(wanted);
  const remoteToo = wanted.place.length > 0 && wanted.workplace.length === 0;
  // Their resume says which titles to look for.
  const unsaid = noResume && wanted.title.length === 0;
  return (
    <section aria-label="Jobs found" aria-busy={searching}>
      <div className="px-4 py-8 lg:px-5">
        <h2 tabIndex={-1} className="display text-d3 outline-none">
          {searching ? "Looking" : problem ? "This search did not work" : "No job fits all of this"}
        </h2>
        {problem ? (
          <div className="mt-4 max-w-xl">
            <Trouble message={problem} />
          </div>
        ) : (
          <p className="mt-2 max-w-[60ch]">
            {unknown.length > 0 && <b>No place here is called {unknown.join(" or ")}. </b>}
            {unknown.length > 0
              ? "Try a city, a state or a country."
              : filters > 0
                ? "Try fewer filters, a shorter title, another place, or more days."
                : "Try a shorter title, another place, or more days."}
          </p>
        )}
        <div className="mt-5 flex flex-wrap gap-3">
          {problem && (
            <Button look={bar ? "plain" : "main"} onClick={onRetry}>
              Try again
            </Button>
          )}
          {!problem && unsaid && (
            <ButtonLink look="main" href="/start">
              Add your resume
            </ButtonLink>
          )}
          {!problem && more && (
            <Button look={bar || unsaid ? "plain" : "main"} busy={more.busy} onClick={more.load}>
              Look further
            </Button>
          )}
          {!problem && filters > 0 && (
            <Button look={bar || unsaid || more ? "plain" : "main"} onClick={() => onChange(NO_FILTERS)}>
              Clear the {plural(filters, "filter")}
            </Button>
          )}
          {!problem && days && (
            <Button
              look={bar || unsaid || more || filters > 0 ? "plain" : "main"}
              onClick={() => onChange({ postedWithinDays: 30 })}
            >
              Look back 30 days
            </Button>
          )}
          {!problem && remoteToo && (
            <Button onClick={() => onChange({ workplace: ["remote", "hybrid", "onsite"] })}>Add remote jobs</Button>
          )}
        </div>
        <div role="status">
          {more?.problem ? (
            <p className="mt-3 text-bad">{more.problem}</p>
          ) : (
            more?.tried && !more.busy && <p className="mt-3">Nothing there either. There is more to look through.</p>
          )}
        </div>
        {bar && <div className="mt-8 max-w-md">{bar}</div>}
      </div>
    </section>
  );
}

/** Pages after the first. They belong to one search and go when it changes. */
function useLaterPages(search: string, firstCursor: string | null) {
  const [state, setState] = useState({ search, jobs: [] as Job[], cursor: firstCursor, started: false });
  const { busy, run } = useAct();
  const [problem, setProblem] = useState<string | null>(null);
  const now = state.search === search ? state : { search, jobs: [], cursor: firstCursor, started: false };
  // Until a second page is read, the cursor is the one the newest first page came with.
  const cursor = now.started ? now.cursor : firstCursor;
  const load = async () => {
    if (!cursor) return;
    const answer = await run(() => readJson<JobPage>(`/data/jobs?${search}&cursor=${encodeURIComponent(cursor)}`));
    setProblem(answer.ok ? null : answer.message);
    if (!answer.ok) return;
    const { jobs, nextCursor } = answer.value;
    flushSync(() => setState({ search, jobs: [...now.jobs, ...jobs], cursor: nextCursor, started: true }));
    // The button is far below now, or gone. It goes on with the first of the new ones.
    if (jobs[0]) rowOf(jobs[0].listingId)?.focus({ preventScroll: true });
  };
  return { jobs: now.jobs, cursor, busy, problem, load, tried: now.started };
}

const scoreIn = (answer?: Answer<JobDetail>) => (answer?.ok ? answer.value.score : null);

type Read = ReadonlyMap<string, Answer<JobDetail>>;
const jobPath = (listingId: string) => `/data/jobs/${encodeURIComponent(listingId)}`;

/** Reads a job when the person stays on it, and once only. */
function useDetail(listingId: string | null, read: Read, keep: (listingId: string, answer: Answer<JobDetail>) => void) {
  const known = listingId ? read.get(listingId) : undefined;
  useEffect(() => {
    if (!listingId || known) return;
    const gone = new AbortController();
    const timer = setTimeout(() => {
      readJson<JobDetail>(jobPath(listingId), gone.signal).then(
        (answer) => keep(listingId, answer),
        () => {
          if (!gone.signal.aborted)
            keep(listingId, refusal("no_answer", "This job could not be read. Reload the page to try again."));
        },
      );
    }, 120);
    return () => {
      clearTimeout(timer);
      gone.abort();
    };
  }, [listingId, known, keep]);
  return { job: known?.ok ? known.value : null, problem: known && !known.ok ? known.message : null };
}
