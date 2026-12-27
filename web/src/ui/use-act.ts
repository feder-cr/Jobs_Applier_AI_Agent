"use client";

import { useCallback, useState } from "react";
import type { Answer } from "@/site/answer";
import { signInPath } from "@/site/next-param";

/**
 * Runs a server action. `busy` is true meanwhile. An action that never answered comes back as a refusal in words too,
 * so callers have one way to fail; someone who was signed out goes to sign in and comes back.
 */
export function useAct() {
  const [busy, setBusy] = useState(false);
  const run = useCallback(async <T>(work: () => Promise<Answer<T>>): Promise<Answer<T>> => {
    setBusy(true);
    try {
      const answer = await work();
      if (!answer.ok && answer.code === "signed_out") {
        window.location.assign(signInPath(window.location.pathname + window.location.search));
      }
      return answer;
    } catch {
      return {
        ok: false,
        code: "no_answer",
        message: "AIHawk did not answer. Check your connection and try again.",
        extra: {},
      };
    } finally {
      setBusy(false);
    }
  }, []);
  return { busy, run };
}
