import { z } from "zod";
import { readJson, route } from "@/server/http";

const drafts = z.object({
  drafts: z
    .array(
      z.object({
        fieldId: z.string().min(1).max(640),
        value: z.union([z.string().max(10_000), z.array(z.string().max(1000)).max(200)]),
        basis: z.string().max(1000),
      }),
    )
    .max(200),
});

export const PUT = route<{ id: string }>(async ({ me, params, request }) =>
  me.ai.saveAnswerDrafts(params.id, (await readJson(request, drafts)).drafts),
);
