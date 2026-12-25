import { ApiError } from "@/contract/errors";
import { fileNameFor } from "@/resume/document";
import { pdfFor } from "@/site/pdf";

/** The version for this job. Once approved, the very file that is sent. */
export async function GET(_: Request, { params }: RouteContext<"/resume/for/[listingId]/resume.pdf">) {
  const { listingId } = await params;
  return pdfFor(async (me) => {
    const made = (await me.resumes.tailored()).find((one) => one.listingId === listingId);
    if (!made) throw new ApiError(404, "tailored_resume_not_found", "There is no resume made for this job.");
    return { bytes: await me.resumes.renderTailored(listingId), fileName: fileNameFor(made.document) };
  });
}
