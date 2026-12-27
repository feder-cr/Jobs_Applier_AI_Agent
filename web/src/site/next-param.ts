const HERE = "https://here.invalid";

/** Where to go after signing in: a path of this site, or the fallback. Never another site, whatever the link says. */
export function safeNext(next: unknown, fallback = "/jobs"): string {
  if (typeof next !== "string" || !next.startsWith("/") || next.length > 4000) return fallback;
  // The URL parser decides, because it is what the browser will use: it reads "/\evil.example" as "//evil.example".
  if (!URL.canParse(next, HERE)) return fallback;
  const url = new URL(next, HERE);
  if (url.origin !== HERE || url.pathname.startsWith("//") || url.pathname.startsWith("/sign-in")) return fallback;
  return url.pathname + url.search + url.hash;
}

export function signInPath(next?: string | null): string {
  const to = safeNext(next, "");
  return to && to !== "/jobs" ? `/sign-in?next=${encodeURIComponent(to)}` : "/sign-in";
}

/** Someone new sets things up first, unless they were on their way to a page: connecting an app, for one, goes on there. */
export function afterSignIn(next: string, created: boolean): string {
  return created && next === "/jobs" ? "/start" : next;
}

/** What someone is told who has to sign in first, on the way from an app or a program that waits for them. */
export function whySignIn(next: string): string | null {
  if (next.startsWith("/oauth/authorize?")) return "An app wants to use AIHawk for you. Sign in, then you decide.";
  if (/^\/link\b/.test(next)) return "Sign in, then you link your computer.";
  return null;
}
