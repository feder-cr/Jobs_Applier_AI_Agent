// The routes an app calls by itself. Some apps run in a browser, on a site of their own, so any site may read the
// answers: nothing here looks at a cookie, and a request is worth only what it carries.
import { ApiError } from "../../contract/errors";
import { logFailure } from "../log";
import { OAuthError } from "./error";

const ANY_SITE = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers":
    "Authorization, Content-Type, Accept, Mcp-Protocol-Version, Mcp-Session-Id, Mcp-Method, Mcp-Name, Last-Event-ID",
  "Access-Control-Expose-Headers": "WWW-Authenticate, Retry-After",
  "Access-Control-Max-Age": "86400",
};

export const preflight = () => new Response(null, { status: 204, headers: ANY_SITE });

export function fromAnySite(handler: (request: Request) => Promise<Response>) {
  return async (request: Request): Promise<Response> => {
    const response = await handler(request).catch((error) => refusal(error, request));
    for (const [name, value] of Object.entries(ANY_SITE)) response.headers.set(name, value);
    if (!response.headers.has("Cache-Control")) response.headers.set("Cache-Control", "no-store");
    return response;
  };
}

function refusal(error: unknown, request: Request): Response {
  const says = (status: number, code: string, words: string) =>
    Response.json({ error: code, error_description: words }, { status });
  if (error instanceof OAuthError) return says(400, error.code, error.message);
  if (error instanceof ApiError && error.status < 500) return says(error.status, "invalid_request", error.message);
  logFailure("request_failed", error, { method: request.method, path: new URL(request.url).pathname });
  return says(503, "temporarily_unavailable", "AIHawk cannot do this right now. Try again in a minute.");
}

/** Metadata is the same for everyone and changes only with a new version of this server. */
export const metadata = (read: () => object) =>
  fromAnySite(async () => Response.json(read(), { headers: { "Cache-Control": "public, max-age=3600" } }));
