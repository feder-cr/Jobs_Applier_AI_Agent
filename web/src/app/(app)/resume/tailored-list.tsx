"use client";

import Link from "next/link";
import { useState } from "react";
import type { TailoredResume } from "@/contract/schema";
import { deleteResumeFor } from "@/site/actions/resume";
import { plural } from "@/site/words";
import { Button, ButtonLink, buttonClass } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { FieldError } from "@/ui/field";
import { handFocus } from "@/ui/hand-focus";
import { Mark } from "@/ui/status";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { When } from "@/ui/when";

export type Made = Omit<TailoredResume, "document" | "changes"> & { changes: number };

/** Versions of the resume for one job each. Only the approved ones are ever sent, and only to that job. */
export function TailoredList({ tailored, onDeleted }: { tailored: Made[]; onDeleted: (gone: Made) => void }) {
  const [asking, setAsking] = useState<Made | null>(null);
  return (
    <section id="for-jobs" className="border-rule border-t pt-5">
      <header className="pb-3">
        <h2 className="display text-d4">For one job</h2>
        <p className="mt-2 text-pretty">
          {tailored.length > 0
            ? "An approved one goes with your application to that job, and to no other."
            : "Your AI can fit this resume to a job: other words and another order, and nothing you did not write. Open a job, and ask for it there."}
        </p>
      </header>
      <ul className="empty:hidden">
        {tailored.map((made) => (
          <li key={made.listingId} className="flex flex-wrap items-center gap-x-6 gap-y-2 border-rule border-t py-3.5">
            <div className="min-w-0 flex-1 [overflow-wrap:anywhere] max-sm:basis-full">
              <Link
                href={pageOf(made)}
                className="relative leading-snug hover:underline pointer-coarse:after:absolute pointer-coarse:after:-inset-y-2.5 pointer-coarse:after:inset-x-0"
              >
                {made.jobTitle ?? "A job"}
              </Link>
              <p className="flex flex-wrap gap-x-3 text-muted">
                {made.company && <b>{made.company}</b>}
                <span>{plural(made.changes, "change")}</span>
                <When at={made.createdAt} ago />
              </p>
              <p className={cx("flex items-center gap-2", made.state === "approved" && "text-good")}>
                <Mark tone={made.state === "approved" ? "done" : "waiting"} />
                {made.state === "approved" ? "Approved" : "Waits for your yes"}
              </p>
            </div>
            <span className={cx("flex items-center gap-3 sm:-mr-1.5", made.state === "approved" && "max-sm:-ml-1.5")}>
              {made.state === "approved" ? (
                <a href={`${pageOf(made)}/resume.pdf`} download className={buttonClass({ look: "quiet" })}>
                  Download
                  <span className="sr-only"> the resume for {made.jobTitle}</span>
                </a>
              ) : (
                <ButtonLink href={pageOf(made)}>
                  Read it<span className="sr-only">: the resume for {made.jobTitle}</span>
                </ButtonLink>
              )}
              <Button look="quiet" onClick={() => setAsking(made)}>
                Delete
                <span className="sr-only"> the resume for {made.jobTitle}</span>
              </Button>
            </span>
          </li>
        ))}
      </ul>
      <DeleteTailored made={asking} onClose={() => setAsking(null)} onDeleted={onDeleted} />
    </section>
  );
}

const pageOf = ({ listingId }: Pick<Made, "listingId">) => `/resume/for/${encodeURIComponent(listingId)}`;

export function DeleteTailored<M extends Pick<Made, "listingId" | "company" | "state">>({
  made,
  onClose,
  onDeleted,
}: {
  /** The one to ask about, or null while nothing is asked. */
  made: M | null;
  onClose: () => void;
  onDeleted: (made: M) => void;
}) {
  const say = useSay();
  const { busy, run } = useAct();
  const [trouble, setTrouble] = useState<string | null>(null);
  const remove = async () => {
    if (!made) return;
    const answer = await run(() => deleteResumeFor({ listingId: made.listingId }));
    if (!answer.ok) return setTrouble(answer.message);
    handFocus(onClose, "#for-jobs h2");
    onDeleted(made);
    say("Deleted.");
  };
  return (
    <Dialog
      open={made !== null}
      onClose={onClose}
      title="Delete this version?"
      actions={
        <>
          <Button look="danger" onClick={remove} busy={busy}>
            Delete it
          </Button>
          <Button look="quiet" onClick={onClose}>
            Keep it
          </Button>
        </>
      }
    >
      <p>
        {made?.state === "approved" ? "Your usual resume goes" : "Nothing else changes. Your usual resume goes"} with
        your application to {made?.company ?? "this company"} then. An application that is already prepared keeps the
        resume it has.
      </p>
      {trouble && (
        <div role="alert">
          <FieldError>{trouble}</FieldError>
        </div>
      )}
    </Dialog>
  );
}
