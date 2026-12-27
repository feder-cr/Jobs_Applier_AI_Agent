import { cookies } from "next/headers";
import { SESSION_COOKIE, SESSION_OPTIONS } from "./session";

/** Here while someone wants dark mode in this browser. */
export const DARK_COOKIE = "__Host-aihawk-dark";
export const DARK_OPTIONS = { ...SESSION_OPTIONS, maxAge: 365 * 24 * 60 * 60 } as const;

/**
 * AIHawk is light, whatever the computer is set to. Dark is for someone who is signed in and switched it on, because the
 * switch is in the app: a page anyone can open would have no way back.
 */
export async function isDark(): Promise<boolean> {
  const jar = await cookies();
  return jar.get(DARK_COOKIE)?.value === "1" && Boolean(jar.get(SESSION_COOKIE)?.value);
}
