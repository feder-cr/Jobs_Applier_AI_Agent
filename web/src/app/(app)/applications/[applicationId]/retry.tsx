"use client";

import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import type { Application } from "@/contract/schema";
import { applyToJobs } from "@/site/actions/applications";
import { Button } from "@/ui/button";
import { FieldError } from "@/ui/field";
import { tellHawk } from "@/ui/mascot";
import { useAct } from "@/ui/use-act";
import { focusNextTitle } from "../title";

/** The same job again, in the same way as before. `inline` is for the end of a sentence in a list. */
export function Retry({
  app,
  inline,
}: {
  app: Pick<Application, "listingId" | "url" | "review" | "title">;
  inline?: boolean;
}) {
  const router = useRouter();
  const { busy, run } = useAct();
  const [trouble, setTrouble] = useState<string | null>(null);
  // Pressing twice, or after an answer that got lost, asks for the same application and never for a second one.
  const requestId = useRef<string>(null);
  const job = app.listingId ? { listingId: app.listingId } : app.url ? { jobUrl: app.url } : null;
  if (!job) return null;
  const again = async () => {
    setTrouble(null);
    requestId.current ??= crypto.randomUUID();
    const answer = await run(() =>
      applyToJobs({ requestId: requestId.current ?? "", review: app.review, jobs: [job] }),
    );
    if (!answer.ok) return setTrouble(answer.message);
    const [result] = answer.value.results;
    if (result?.ok) {
      if (!app.review) tellHawk("sent");
      focusNextTitle();
      router.push(`/applications/${result.application.applicationId}`);
      return router.refresh();
    }
    requestId.current = null;
    setTrouble(result?.message ?? "This did not work. Try again in a minute.");
  };
  const alert = trouble && (
    <div role="alert">
      <FieldError>{trouble}</FieldError>
    </div>
  );
  if (inline) {
    return (
      <>
        {" "}
        <button
          type="button"
          onClick={busy ? undefined : again}
          aria-disabled={busy || undefined}
          aria-busy={busy || undefined}
          aria-label={`Try again: ${app.title ?? "this application"}`}
          className="link relative z-1 text-ink pointer-coarse:after:absolute pointer-coarse:after:-inset-3"
        >
          {busy ? "Trying again" : "Try again"}
        </button>
        {alert}
      </>
    );
  }
  return (
    <div>
      <div className="flex flex-wrap items-center gap-x-5 gap-y-2">
        <Button look="main" onClick={again} busy={busy}>
          Try again
        </Button>
        <p>{app.review ? "You read the form again before it goes." : "It goes out without a review, as before."}</p>
      </div>
      {alert}
    </div>
  );
}
