import { readBytes } from "@/server/http";
import { fromAnySite, preflight } from "@/server/oauth/http";
import { exchange } from "@/server/oauth/tokens";

export const POST = fromAnySite(async (request) => {
  const form = Buffer.from(await readBytes(request, 16 * 1024)).toString();
  return Response.json(await exchange(new URLSearchParams(form)));
});
export const OPTIONS = preflight;
