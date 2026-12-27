import { route } from "@/server/http";
import { pdfResponse } from "@/server/pdf-response";

export const GET = route<{ listingId: string }>(async ({ me, params }) =>
  pdfResponse(await me.resumes.renderTailored(params.listingId), "resume.pdf"),
);
