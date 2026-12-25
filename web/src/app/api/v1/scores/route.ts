import { z } from "zod";
import { scoreSchema } from "@/contract/schema";
import { readJson, route } from "@/server/http";

const input = z.object({
  scores: z
    .array(z.object({ listingId: z.string().min(1).max(128), score: scoreSchema }))
    .min(1)
    .max(100),
});

export const PUT = route(async ({ me, request }) => me.ai.saveScores((await readJson(request, input)).scores));
