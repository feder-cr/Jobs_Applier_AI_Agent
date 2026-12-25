import { z } from "zod";
import { resumeDraftInput } from "@/contract/schema";
import { readJson } from "@/server/http";
import { actAsPerson } from "@/site/act";

/** What is being written, as the PDF it would be. Not an action: those wait for one another, and saving goes first. */
export async function POST(request: Request) {
  // Read only once it is known who sends it, and no more than a resume can be.
  const answer = await actAsPerson(z.undefined(), undefined, async (me) =>
    me.resumes.render(await readJson(request, resumeDraftInput)),
  );
  const headers = { "Cache-Control": "no-store", "Cross-Origin-Resource-Policy": "same-origin" };
  if (!answer.ok) return Response.json(answer, { headers });
  return new Response(answer.value.slice(), { headers: { ...headers, "Content-Type": "application/pdf" } });
}
