/** What the hawk hears about. It shows it, and says nothing: whatever matters is in words on the page as well. */
export type HawkNews = "working" | "found" | "waiting" | "sent" | "failed" | "done";

let latest: { news: HawkNews; at: number } | null = null;

/** Tells the hawk, from anywhere in the browser. */
export function tellHawk(news: HawkNews) {
  latest = { news, at: performance.now() };
  window.dispatchEvent(new CustomEvent("hawk", { detail: news }));
}

/** What was said just before anyone was there to hear it, as when a page has only now opened. */
export function justSaid(): HawkNews | null {
  const said = latest && performance.now() - latest.at < 2500 ? latest.news : null;
  latest = null;
  return said;
}
