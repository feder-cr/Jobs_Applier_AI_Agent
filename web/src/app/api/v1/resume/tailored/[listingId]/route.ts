import { z } from "zod";
import { resumeDocumentSchema } from "@/contract/schema";
import { readJson, route } from "@/server/http";
import { notThere } from "@/server/resume/tailored";

type Params = { listingId: string };

export const GET = route<Params>(async ({ me, params }) => {
  const found = (await me.resumes.tailored()).find(({ listingId }) => listingId === params.listingId);
  if (!found) throw notThere();
  return found;
});

export const PUT = route<Params>(async ({ me, params, request }) => {
  const { document } = await readJson(request, z.object({ document: resumeDocumentSchema }));
  return me.resumes.propose(params.listingId, document);
});

export const DELETE = route<Params>(({ me, params }) => me.resumes.deleteTailored(params.listingId));
