// What the person's own AI is doing, kept in their browser, so that a page or a tab opened later still follows it.
import { z } from "zod";
import { type AiTask, type AiTaskInput, aiTaskInput, aiTaskSchema } from "@/contract/schema";

export interface AiWork extends Pick<AiTask, "taskId" | "state" | "message"> {
  asked: AiTaskInput;
}

const PLACE = "aihawk-ai";
const kept = z.object({
  who: z.string(),
  work: z.array(aiTaskSchema.pick({ taskId: true, state: true, message: true }).extend({ asked: aiTaskInput })),
});

/** `who` is the sign-in it belongs to: the next person at this browser is not told what the last one asked for. */
export function keptWork(who: string): AiWork[] {
  try {
    const read = kept.parse(JSON.parse(localStorage.getItem(PLACE) ?? ""));
    return read.who === who ? read.work : [];
  } catch {
    return []; // Nothing is there, it was written by another version, or this browser keeps nothing.
  }
}

/** Changes what is there now, which another tab may have added to. */
export function keepWork(who: string, change: (had: AiWork[]) => AiWork[]): void {
  try {
    localStorage.setItem(PLACE, JSON.stringify({ who, work: change(keptWork(who)) }));
  } catch {
    // This browser keeps nothing, so the work is followed while the page is open.
  }
}
