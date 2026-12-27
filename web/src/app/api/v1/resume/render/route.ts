import { resumeDraftInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";
import { pdfResponse } from "@/server/pdf-response";

export const POST = route(async ({ me, request }) =>
  pdfResponse(await me.resumes.render(await readJson(request, resumeDraftInput)), "resume.pdf"),
);
