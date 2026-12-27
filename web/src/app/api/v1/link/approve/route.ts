import type { NextRequest } from "next/server";
import { ApiError } from "@/contract/errors";
import { approveLink } from "@/server/ai/link";
import { linkRoute } from "@/server/ai/link-http";
import { readBytes } from "@/server/http";
import { findKey } from "@/server/keys";
import { sameOrigin } from "@/site/origin";
import { SESSION_COOKIE } from "@/site/session";

/** The yes from the page at /link. A browser sends it as a form, and goes back to that page. */
export const POST = linkRoute(async ({ request }) => {
  if (!sameOrigin(request.headers)) throw new ApiError(403, "other_site", "Open AIHawk in its own tab and try again.");
  const code = new URLSearchParams(Buffer.from(await readBytes(request, 1000)).toString()).get("code") ?? "";
  const key = (request as NextRequest).cookies.get(SESSION_COOKIE)?.value;
  const person = key ? await findKey(key, "person") : null;
  const linked = person && (await approveLink(person, code).catch(whenRefused));
  // Otherwise the page says what is wrong, or sends them to sign in.
  const to = linked ? "/link?linked" : "/link?late";
  return new Response(null, { status: 303, headers: { Location: to } });
});

function whenRefused(error: unknown): false {
  if (error instanceof ApiError) return false;
  throw error;
}
