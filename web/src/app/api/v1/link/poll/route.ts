import { pollLink } from "@/server/ai/link";
import { linkRoute, pollInput } from "@/server/ai/link-http";
import { readJson } from "@/server/http";

export const POST = linkRoute(async ({ request }) => pollLink((await readJson(request, pollInput)).secret));
