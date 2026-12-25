import { greet } from "@/server/ai/link";
import { computerRoute, helloInput } from "@/server/ai/link-http";
import { readJson } from "@/server/http";

export const POST = computerRoute(async ({ person, request }) => greet(person, await readJson(request, helloInput)));
