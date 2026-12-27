import { takeResult } from "@/server/ai/link";
import { computerRoute, resultInput } from "@/server/ai/link-http";
import { readJson } from "@/server/http";

export const maxDuration = 60;

export const POST = computerRoute<{ taskId: string }>(async ({ person, params, request }) =>
  takeResult(person, params.taskId, await readJson(request, resultInput)),
);
