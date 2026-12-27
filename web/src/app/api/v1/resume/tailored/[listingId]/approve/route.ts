import { z } from "zod";
import { resumeDocumentSchema } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const POST = route<{ listingId: string }>(async ({ me, params, request }) => {
  const { document } = await readJson(request, z.object({ document: resumeDocumentSchema }));
  return me.resumes.approveTailored(params.listingId, document);
});
