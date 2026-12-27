"use client";

import { useEffect, useRef } from "react";
import type { Step } from "@/site/start-steps";

/** The button that was pressed is gone with its step, so the focus goes to the name of the next one. */
export function FollowStep({ step }: { step: Step }) {
  const before = useRef(step);
  useEffect(() => {
    if (before.current === step) return;
    before.current = step;
    document.getElementById(`step-${step}`)?.focus();
  }, [step]);
  return null;
}
