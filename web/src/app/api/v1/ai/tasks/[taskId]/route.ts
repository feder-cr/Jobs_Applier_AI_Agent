import { route } from "@/server/http";

/** Asking for a task that was left lying takes it up again, after the answer. */
export const maxDuration = 300;

export const GET = route<{ taskId: string }>(({ me, params }) => me.ai.task(params.taskId));
