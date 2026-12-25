import { nextTask } from "@/server/ai/link";
import { computerRoute } from "@/server/ai/link-http";

export const maxDuration = 60;

/** Answers 204 when there was nothing to do for a while. The computer then asks again. */
export const GET = computerRoute(async ({ person, request }) => (await nextTask(person, request.signal)) ?? undefined);
