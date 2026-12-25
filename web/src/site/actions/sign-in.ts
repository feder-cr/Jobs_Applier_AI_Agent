"use server";

import { cookies, headers } from "next/headers";
import { signInStartInput, signInVerifyInput } from "@/contract/schema";
import { visitorOf } from "@/server/limits";
import { act } from "../act";
import { backend } from "../backend";
import { SESSION_COOKIE, SESSION_OPTIONS } from "../session";

const visitor = async () => visitorOf(await headers());

export async function startSignIn(input: { email: string }) {
  return act(signInStartInput, input, async ({ email }) => (await backend()).startSignIn(email, await visitor()));
}

export async function verifySignIn(input: { signInId: string; code: string }) {
  const read = signInVerifyInput.pick({ signInId: true, code: true });
  return act(read, input, async ({ signInId, code }) => {
    // The page says what is agreed to above the button that asks for the code.
    const proof = { signInId, code, acceptTerms: true as const, device: "AIHawk website" };
    const { apiKey, created } = await (await backend()).verifySignIn(proof, await visitor());
    (await cookies()).set(SESSION_COOKIE, apiKey, SESSION_OPTIONS);
    return { created };
  });
}
