// A company's logo, from a service that knows it by the company's web address (https://docs.context.dev/brand/logo-link).
// It passes through here, so that no one else learns which jobs somebody reads. Nothing of it is stored: browsers and the
// network in front of this site keep it for as long as the service says.
import { keyedHash, sameSecret } from "./crypto";
import { env } from "./env";
import { log } from "./log";

const HOST = /^(?=.{4,253}$)(?:[a-z\d](?:[a-z\d-]{0,61}[a-z\d])?\.)+[a-z][a-z\d-]{0,61}[a-z\d]$/;
const PICTURES = new Set(["image/png", "image/jpeg", "image/webp", "image/svg+xml", "image/gif", "image/avif"]);
const LARGEST = 1024 * 1024;
/** The service looks a new logo up on the company's own site, which takes it a few seconds the first time. */
const PATIENCE = 9000;

/** Only what this server wrote into a list of jobs can be asked for, or the route would fetch logos for the whole world. */
const keyOf = (host: string) => keyedHash("logo", host).subarray(0, 12).toString("base64url");

/** Where the logo is on this site, or null when the web address of the company is not known. */
export function logoPath(domain: string | null): string | null {
  const host = domain?.toLowerCase() ?? "";
  if (!env().LOGOS_CLIENT_ID || !HOST.test(host)) return null;
  return `/logo/${host}?key=${keyOf(host)}`;
}

export async function logoOf(host: string, key: string): Promise<Response> {
  const { LOGOS_CLIENT_ID: publicClientId, LOGOS_API_URL, SITE_URL } = env();
  if (!publicClientId || !HOST.test(host) || !sameSecret(key, keyOf(host))) return none("no-store");
  const address = `${LOGOS_API_URL}/?${new URLSearchParams({ publicClientId, domain: host, type: "icon", theme: "light" })}`;
  try {
    const answer = await fetch(address, {
      headers: { Referer: `${SITE_URL}/` },
      redirect: "error",
      signal: AbortSignal.timeout(PATIENCE),
    });
    if (!answer.ok) {
      log("logo_refused", { status: answer.status });
      return none(SOON);
    }
    const kind = answer.headers.get("content-type")?.split(";")[0] ?? "";
    // For a company it does not know it draws a letter. The site has its own for that.
    if (answer.headers.get("x-logolink-cache") === "monogram" || !PICTURES.has(kind)) return none(TOMORROW);
    const picture = await answer.arrayBuffer();
    if (picture.byteLength === 0 || picture.byteLength > LARGEST) return none(TOMORROW);
    return new Response(picture, {
      headers: {
        ...SAFE,
        "Content-Type": kind,
        "Cache-Control": answer.headers.get("cache-control") ?? "public, max-age=86400",
      },
    });
  } catch {
    // Too slow, or not there. It has often found it by the time someone asks again.
    return none(SOON);
  }
}

const SOON = "public, max-age=60";
const TOMORROW = "public, max-age=86400";
/** An SVG is a document, and one that is opened by itself could run a script as this site. This stops it. */
const SAFE = {
  "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; sandbox",
  "Cross-Origin-Resource-Policy": "same-origin",
};
const none = (cache: string) => new Response(null, { status: 404, headers: { ...SAFE, "Cache-Control": cache } });
