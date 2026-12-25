"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import type { handOff } from "@/ai-tasks/links";
import type { Job } from "@/contract/schema";
import { scoreTasks, toScore } from "@/site/ai-work";
import { plural } from "@/site/words";
import { AiTrouble, HandOff } from "@/ui/ai-parts";
import { isMoving, useAiWork } from "@/ui/ai-tasks";
import { Button, ButtonLink } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { Mark } from "@/ui/status";

/** The jobs being scored now, here or since before the page was opened. */
export function useScoring(): ReadonlySet<string> {
  const { work } = useAiWork();
  return new Set(work.filter(isMoving).flatMap(({ asked }) => (asked.kind === "score_jobs" ? asked.listingIds : [])));
}

/** Asks the person's AI how well the first jobs of the list fit, or hands that to their Claude. */
export function ScoreJobs({
  jobs,
  ai,
  landing,
  noResume,
  claude,
}: {
  jobs: Job[];
  ai: boolean;
  /** The scores are made and on their way here. */
  landing: boolean;
  noResume: boolean;
  claude: ReturnType<typeof handOff>;
}) {
  const { work, busy, start } = useAiWork();
  const [asking, setAsking] = useState(false);
  const refreshOnReturn = useReturn();
  const scoring = useScoring();
  const listingIds = toScore(jobs);
  const trouble = work.find(({ asked, state }) => asked.kind === "score_jobs" && state === "failed")?.message;
  const resting = scoring.size === 0 && !landing;
  return (
    <>
      <span role="status" className="empty:hidden">
        {!resting && (
          <span className="flex min-h-11 items-center gap-2 text-muted">
            <Mark tone="working" />
            {scoring.size > 0 ? `Your AI scores ${plural(scoring.size, "job")}` : "Getting what your AI made"}
          </span>
        )}
      </span>
      {resting && listingIds.length > 0 && (
        <div className="-mx-1.5 flex items-center gap-x-1">
          {ai ? (
            <Button look="quiet" onClick={() => start(scoreTasks(listingIds))} busy={busy}>
              Score {plural(listingIds.length, "job")}
            </Button>
          ) : (
            <ButtonLink look="quiet" href="/ai">
              Score these
            </ButtonLink>
          )}
          <Button
            look="quiet"
            aria-label="Score with Claude"
            onClick={() => {
              setAsking(true);
              refreshOnReturn();
            }}
          >
            With Claude
          </Button>
        </div>
      )}
      {trouble && resting && (
        <div className="my-3 w-full">
          <AiTrouble message={trouble} noResume={noResume} />
        </div>
      )}
      <Dialog open={asking} onClose={() => setAsking(false)} title="Score with Claude">
        <p className="mb-4">
          Your Claude plan works in Claude’s own apps. Claude reads your resume and the jobs through AIHawk there, and
          its scores show up here. For that, AIHawk has to be{" "}
          <Link href="/ai#claude" className="link">
            connected to Claude
          </Link>{" "}
          once.
        </p>
        <HandOff to={claude} />
      </Dialog>
    </>
  );
}

/** Once called, asks for the page again each time the person comes back to it: Claude may have worked meanwhile. */
function useReturn(): () => void {
  const router = useRouter();
  const [away, setAway] = useState(false);
  useEffect(() => {
    if (!away) return;
    const back = () => !document.hidden && router.refresh();
    document.addEventListener("visibilitychange", back);
    window.addEventListener("focus", back); // from another window, which leaves this page in sight
    return () => {
      document.removeEventListener("visibilitychange", back);
      window.removeEventListener("focus", back);
    };
  }, [away, router]);
  return () => setAway(true);
}
