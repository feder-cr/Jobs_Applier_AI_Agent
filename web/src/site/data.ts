import type { PersonApi } from "@/contract/api";
import { type Answer, attempt, refusal } from "./answer";
import { person } from "./session";

/**
 * Reads for our own pages, where a server action would not do: Next runs those one after the other, and moving down a
 * list of jobs must not wait. Signed in by the cookie; another site cannot read the answer.
 */
export async function dataFor<T>(work: (me: PersonApi) => Promise<T>): Promise<Response> {
  const me = await person();
  const answer: Answer<T> = me
    ? await attempt(() => work(me)).catch(() =>
        refusal("unavailable", "AIHawk could not read this just now. Try again in a minute."),
      )
    : refusal("signed_out", "You are signed out. Sign in and try again.");
  return Response.json(answer, {
    headers: { "Cache-Control": "no-store", "Cross-Origin-Resource-Policy": "same-origin" },
  });
}
