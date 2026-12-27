import { headers } from "next/headers";
import type { z } from "zod";
import type { PersonApi } from "@/contract/api";
import { ApiError } from "@/contract/errors";
import { type Answer, attempt, refusal } from "./answer";
import { sameOrigin } from "./origin";
import { person } from "./session";

/** Every change goes through here or `actAsPerson`: from our own page, with input of the right shape. */
export async function act<S extends z.ZodType, T>(
  schema: S,
  input: unknown,
  work: (input: z.output<S>) => Promise<T>,
): Promise<Answer<T>> {
  if (!sameOrigin(await headers())) return refusal("other_site", "Open AIHawk in its own tab and try again.");
  const read = schema.safeParse(input);
  if (!read.success) return refusal("invalid", "Something in this form is not right. Check it and try again.");
  return attempt(() => work(read.data));
}

export async function actAsPerson<S extends z.ZodType, T>(
  schema: S,
  input: unknown,
  work: (me: PersonApi, input: z.output<S>) => Promise<T>,
): Promise<Answer<T>> {
  return act(schema, input, async (read) => work(await signedInPerson(), read));
}

async function signedInPerson(): Promise<PersonApi> {
  const me = await person();
  if (!me) throw new ApiError(401, "signed_out", "You are signed out. Sign in and try again.");
  return me;
}
