import { APIConnectionError, APIError } from "@tsenta/sdk";
import { ApiError } from "../../contract/errors";

/**
 * What a failed call says about the change it asked for. `refused`: it was not made, and asking again is the same.
 * `later`: it was not made, and may be soon. `unknown`: it may have been made.
 */
export type Outcome = "refused" | "later" | "unknown";

/** Throws on anything that is no answer of the API's. */
export function outcomeOf(error: unknown): Outcome {
  if (error instanceof APIConnectionError) return "unknown"; // no answer: a timeout is one of these too
  if (!(error instanceof APIError)) throw error;
  if (error.status === 429 || error.status === 503 || isOurTrouble(error)) return "later";
  return error.status >= 400 && error.status < 500 ? "refused" : "unknown";
}

/** AIHawk's own account was refused: a key that does not work, or no credit left. Nothing the person did or can change. */
export function isOurTrouble(error: unknown): boolean {
  if (!(error instanceof APIError)) return false;
  return [401, 402, 403].includes(error.status) || error.code === "jobs_quota_exceeded";
}

/** What to tell the person when a call failed in a way its caller had no words for. Null when the API did not do it. */
export function unanswered(error: unknown): ApiError | null {
  if (!(error instanceof APIError || error instanceof APIConnectionError)) return null;
  if (isOurTrouble(error)) {
    return new ApiError(503, "unavailable", "AIHawk cannot do this right now. Try again later.");
  }
  if (error instanceof APIError && error.status === 429) {
    const retryAfterSeconds = Math.ceil(error.retryAfter ?? 30);
    return new ApiError(429, "rate_limited", "Too much at once. Try again in a minute.", { retryAfterSeconds });
  }
  return new ApiError(503, "unavailable", "AIHawk cannot do this right now. Try again in a minute.");
}
