"use client";

import Link from "next/link";
import type { JobDetail } from "@/contract/schema";
import { AiTrouble } from "@/ui/ai-parts";
import { isMoving, useAiWork } from "@/ui/ai-tasks";
import { Button, ButtonLink } from "@/ui/button";
import { Mark } from "@/ui/status";

function useTailoring(listingId: string) {
  const { work, busy, start } = useAiWork();
  const mine = work.find(({ asked }) => asked.kind === "tailor_resume" && asked.listingId === listingId);
  return {
    working: mine !== undefined && isMoving(mine),
    failed: mine?.state === "failed" ? mine.message : null,
    busy,
    start: () => start([{ kind: "tailor_resume", listingId }]),
  };
}

export function TailorButton({ listingId, ai, disabled }: { listingId: string; ai: boolean; disabled: boolean }) {
  const { working, busy, start } = useTailoring(listingId);
  if (!ai) return <ButtonLink href="/ai">Tailor resume</ButtonLink>;
  return (
    // While it works it keeps the focus, and goes when the resume is there.
    <Button onClick={working ? undefined : start} disabled={disabled} busy={busy} aria-disabled={busy || working}>
      Tailor resume
    </Button>
  );
}

/** The resume their AI made for this job, or how far it is. One that waits for their yes has the eye. */
export function Tailored({
  listingId,
  state,
  waits,
  noResume,
}: {
  listingId: string;
  state: JobDetail["tailoredResume"];
  /** The application has not gone, so a yes still counts. */
  waits: boolean;
  noResume: boolean;
}) {
  const { working, failed } = useTailoring(listingId);
  if (failed && !state) {
    return (
      <div className="mt-4 max-w-[46rem]">
        <AiTrouble message={failed} noResume={noResume} />
      </div>
    );
  }
  const read = `/resume/for/${encodeURIComponent(listingId)}`;
  return (
    <div role="status" className="mt-3 max-w-[46rem] empty:hidden">
      {working && !state && (
        <p className="flex items-start gap-2.5 py-1">
          <Mark tone="working" /> Your AI fits your resume to this job. You can go on meanwhile.
        </p>
      )}
      {state === "approved" && (
        <p className="flex items-start gap-2.5 py-1">
          <Mark tone="done" />
          <span>
            The resume you approved for this job goes with the application.{" "}
            <Link href={read} className="link whitespace-nowrap">
              Open it
            </Link>
          </span>
        </p>
      )}
      {state === "proposed" && (
        <p className="flex items-start gap-2.5 py-1">
          {waits && <Mark tone="waiting" />}
          <span>
            Your AI made a resume for this job. It goes along only once you approve it.{" "}
            <Link href={read} className="link whitespace-nowrap">
              Read it
            </Link>
          </span>
        </p>
      )}
    </div>
  );
}
