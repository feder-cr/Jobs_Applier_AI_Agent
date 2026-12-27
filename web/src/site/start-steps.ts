import type { Profile } from "@/contract/schema";

export const STEPS = ["resume", "details"] as const;
export type Step = (typeof STEPS)[number];

/** What the person gave for a step, in one line. */
export function summaryOf(step: Step, { resume, details }: Profile): string {
  if (step === "resume") return resume?.fileName ?? "";
  return [`${details.firstName} ${details.lastName}`, details.phone].join(", ");
}

/** The step to show: the one that was asked for, or the first that is still open. Null when nothing is. */
export function currentStep(ready: Record<Step, boolean>, asked?: unknown): Step | null {
  return STEPS.find((step) => step === asked) ?? STEPS.find((step) => !ready[step]) ?? null;
}
