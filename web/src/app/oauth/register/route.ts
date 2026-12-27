import { readBytes } from "@/server/http";
import { register } from "@/server/oauth/clients";
import { OAuthError } from "@/server/oauth/error";
import { fromAnySite, preflight } from "@/server/oauth/http";

export const POST = fromAnySite(async (request) => {
  const text = Buffer.from(await readBytes(request, 16 * 1024)).toString();
  let input: unknown;
  try {
    input = JSON.parse(text);
  } catch {
    throw new OAuthError("invalid_client_metadata", "This request is not JSON.");
  }
  return Response.json(register(input), { status: 201 });
});
export const OPTIONS = preflight;
