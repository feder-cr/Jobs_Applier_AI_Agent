import { reviewDraftInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const maxDuration = 120;

export const POST = route<{ id: string }>(async ({ me, params, request }) =>
  me.approve(params.id, await readJson(request, reviewDraftInput)),
);
