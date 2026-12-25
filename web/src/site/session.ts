import { cookies, headers } from "next/headers";
import { redirect } from "next/navigation";
import { cache } from "react";
import type { PersonApi } from "@/contract/api";
import type { Account } from "@/contract/schema";
import { backend } from "./backend";
import { signInPath } from "./next-param";

/** The browser's own AIHawk key. `__Host-` makes the browser refuse it from another domain or without HTTPS. */
export const SESSION_COOKIE = "__Host-aihawk";
export const SESSION_OPTIONS = {
  httpOnly: true,
  secure: true,
  sameSite: "lax",
  path: "/",
  maxAge: 180 * 24 * 60 * 60,
} as const;

/** Who is signed in, or null. Asked once for each request, however many parts of the page need it. */
export const person = cache(async (): Promise<PersonApi | null> => {
  const key = (await cookies()).get(SESSION_COOKIE)?.value;
  return key ? (await backend()).signedIn(key) : null;
});

/** For pages: signed out goes to sign in, and comes back here. */
export async function requirePerson(): Promise<PersonApi> {
  const me = await person();
  if (!me) redirect(signInPath((await headers()).get("x-aihawk-path")));
  return me;
}

/** What the top of every page shows. Null when the server cannot say, so that the page itself still opens. */
export const myAccount = cache(async (): Promise<Account | null> => {
  const me = await person();
  const account = await me?.account().catch(() => null);
  return account ?? null;
});
