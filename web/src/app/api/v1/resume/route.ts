import { MAX_RESUME_BYTES } from "@/contract/schema";
import { readBytes, route } from "@/server/http";
import { pdfResponse } from "@/server/pdf-response";
import { resumeTooLarge } from "@/server/resume-file";

export const GET = route(async ({ me }) => {
  const { bytes, fileName } = await me.getResume();
  return pdfResponse(bytes, fileName);
});

export const PUT = route(async ({ me, request }) => {
  const bytes = await readBytes(request, MAX_RESUME_BYTES, resumeTooLarge());
  return me.putResume({ bytes, fileName: fileNameOf(request) });
});

export const DELETE = route(({ me }) => me.deleteResume());

function fileNameOf(request: Request): string {
  const sent = request.headers.get("x-file-name") ?? "";
  try {
    return decodeURIComponent(sent);
  } catch {
    return sent;
  }
}
