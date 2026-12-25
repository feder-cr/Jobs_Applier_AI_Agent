"use client";

import { useEffect, useRef } from "react";
import type { ApplicationStatus } from "@/contract/schema";
import { Live } from "@/ui/live";
import { type HawkNews, tellHawk } from "@/ui/mascot";

const NEWS: Partial<Record<ApplicationStatus, HawkNews>> = {
  needs_review: "waiting",
  needs_answers: "waiting",
  // It flew when the person sent it. Now that it has arrived, a nod will do.
  sent: "done",
  failed: "failed",
};

/** Follows the applications while one of them is on the way, and tells the hawk what became of it. */
export function Moves({ states }: { states: [applicationId: string, status: ApplicationStatus][] }) {
  const before = useRef<Map<string, ApplicationStatus>>(null);
  useEffect(() => {
    for (const [applicationId, status] of states) {
      const news = NEWS[status];
      if (news && before.current?.get(applicationId) === "sending") tellHawk(news);
    }
    before.current = new Map(states);
  }, [states]);
  return <Live version={states.flat().join()} moving={states.some(([, status]) => status === "sending")} />;
}
