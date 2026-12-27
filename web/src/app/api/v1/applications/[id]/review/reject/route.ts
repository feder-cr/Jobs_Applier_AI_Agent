import { reviewRejectInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const maxDuration = 120;

export const POST = route<{ id: string }>(async ({ me, params, request }) => {
  const { reviewId } = await readJson(request, reviewRejectInput);
  return me.reject(params.id, reviewId);
});
