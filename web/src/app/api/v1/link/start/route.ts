import { startLink } from "@/server/ai/link";
import { linkRoute, placeOf, startInput } from "@/server/ai/link-http";
import { readJson } from "@/server/http";

export const POST = linkRoute(async ({ request, visitor }) => {
  const { device } = await readJson(request, startInput);
  return startLink({ device, place: placeOf(request.headers) }, visitor);
});
