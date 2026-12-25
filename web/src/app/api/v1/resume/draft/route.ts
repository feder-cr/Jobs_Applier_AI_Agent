import { resumeDraftInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const GET = route(({ me }) => me.resumes.draft());

export const PUT = route(async ({ me, request }) => me.resumes.saveDraft(await readJson(request, resumeDraftInput)));
