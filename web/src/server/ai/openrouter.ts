// The one button that brings a key: OpenRouter asks the person, and gives us a key of their own with a limit they set.
// https://openrouter.ai/docs/guides/overview/auth/oauth
import { createHash } from "node:crypto";
import { ApiError } from "../../contract/errors";
import { open, randomSecret, sameSecret, seal } from "../crypto";
import { env } from "../env";
import { readBytes } from "../http";
import type { Person } from "../keys";
import { logFailure } from "../log";
import { setKey } from "./keys";

const PURPOSE = "openrouter-sign-in";
/** What the page OpenRouter shows begins with. The person can change both there. */
const SUGGESTED = { limit: "5", expiration: "90-days" };

/** `kept` stays in the person's browser until they come back. It never goes into an address. */
export function beginOpenRouter(person: Person): { url: string; kept: string } {
  const [state, verifier] = [randomSecret(), randomSecret()];
  const url = `https://openrouter.ai/auth?${new URLSearchParams({
    callback_url: new URL("/ai/openrouter/callback", env().SITE_URL).href,
    code_challenge: createHash("sha256").update(verifier).digest("base64url"),
    code_challenge_method: "S256",
    key_label: "AIHawk",
    ...SUGGESTED,
    state,
  })}`;
  return { url, kept: seal(PURPOSE, person.id, JSON.stringify({ state, verifier })).toString("base64url") };
}

type OpenRouterResult = "connected" | "cancelled" | "failed";

export async function finishOpenRouter(
  person: Person,
  kept: string | undefined,
  { state, code }: { state: string | null; code: string | null },
): Promise<OpenRouterResult> {
  if (!code) return "cancelled";
  const begun = kept ? opened(person, kept) : null;
  // Without this check, someone else's page could give this person a key that is not theirs.
  if (!begun || !state || !sameSecret(begun.state, state)) return "failed";
  try {
    const response = await fetch("https://openrouter.ai/api/v1/auth/keys", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code, code_verifier: begun.verifier, code_challenge_method: "S256" }),
      redirect: "error",
      cache: "no-store",
      signal: AbortSignal.timeout(15_000),
    });
    const answer = JSON.parse(Buffer.from(await readBytes(response, 100_000)).toString()) as { key?: unknown };
    if (!response.ok || typeof answer.key !== "string") return "failed";
    await setKey(person, { provider: "openrouter", key: answer.key });
    return "connected";
  } catch (error) {
    if (!(error instanceof ApiError)) logFailure("openrouter_sign_in_failed", error);
    return "failed";
  }
}

function opened(person: Person, kept: string): { state: string; verifier: string } | null {
  try {
    return JSON.parse(open(PURPOSE, person.id, Buffer.from(kept, "base64url")).toString());
  } catch {
    return null; // changed, or begun by someone who was signed in here before
  }
}
