import type { PersonApi } from "@/contract/api";
import { attempt } from "./answer";
import { person } from "./session";

/** A PDF of the person's own, shown by the browser and never kept by it. */
export async function pdfFor(
  work: (me: PersonApi) => Promise<{ bytes: Uint8Array; fileName: string }>,
): Promise<Response> {
  const me = await person();
  if (!me) return new Response("Sign in to see your resume.", { status: 401 });
  const file = await attempt(() => work(me));
  if (!file.ok) return new Response(file.message, { status: 404 });
  return new Response(file.value.bytes.slice(), {
    headers: {
      "Content-Type": "application/pdf",
      "Content-Disposition": `inline; filename*=UTF-8''${encodeURIComponent(file.value.fileName)}`,
      "Cache-Control": "no-store",
      "Cross-Origin-Resource-Policy": "same-origin",
    },
  });
}
