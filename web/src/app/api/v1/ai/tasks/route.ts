import { aiTaskInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

/** The work goes on after the answer. */
export const maxDuration = 300;

export const POST = route(async ({ me, request }) =>
  Response.json(await me.ai.start(await readJson(request, aiTaskInput)), { status: 202 }),
);
