"use client";

import Link from "next/link";
import { AiTrouble } from "@/ui/ai-parts";
import { isMoving, useAiWork } from "@/ui/ai-tasks";
import { Button } from "@/ui/button";
import { Mark } from "@/ui/status";

/** Asks the person's AI for answers to what is still open. */
export function DraftAnswers({
  applicationId,
  open,
  here,
  changed,
  ai,
}: {
  applicationId: string;
  /** How many open questions have no proposal. */
  open: number;
  /** Whether any proposal has arrived on this page. */
  here: boolean;
  /** The company asks something else now than when the AI looked. */
  changed: boolean;
  ai: boolean;
}) {
  const { work, busy, start } = useAiWork();
  const mine = work.find(({ asked }) => asked.kind === "draft_answers" && asked.applicationId === applicationId);
  if (mine && (isMoving(mine) || (mine.state === "done" && !here))) {
    return (
      <p role="status" className="flex items-center gap-2 text-sm leading-snug">
        <Mark tone="working" className="text-ink" /> Your AI looks for answers in your resume
      </p>
    );
  }
  if (mine?.state === "done" && !changed) {
    return (
      <p role="status" className="text-sm leading-snug">
        What your AI found waits beside the questions. Use it or write your own.
        {open > 0 && " The rest is for you."}
      </p>
    );
  }
  if (open === 0) return null;
  return (
    <div className="grid justify-items-start gap-3">
      {ai ? (
        <Button onClick={() => start([{ kind: "draft_answers", applicationId }])} busy={busy}>
          Draft the open answers
        </Button>
      ) : (
        <Link href="/ai" className="link">
          Let your AI draft the open answers
        </Link>
      )}
      {mine?.state === "failed" && mine.message && <AiTrouble message={mine.message} />}
    </div>
  );
}
