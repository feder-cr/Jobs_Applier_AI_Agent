import { reviewDraftInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const PUT = route<{ id: string }>(async ({ me, params, request }) =>
  me.saveReviewDraft(params.id, await readJson(request, reviewDraftInput)),
);
