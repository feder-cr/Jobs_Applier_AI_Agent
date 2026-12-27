import type { Sign } from "./signs";

export interface Place {
  href: string;
  label: string;
  /** Its drawing at the foot of a phone. Places with one have their own button there, the others are under "More". */
  thumb?: Sign;
  /** Shows how many applications wait for the person. */
  waiting?: boolean;
}

/** The places of the app, in order. A new page gets its line here, and with it its place in every menu. */
export const PLACES: Place[] = [
  { href: "/jobs", label: "Jobs", thumb: "jobs" },
  { href: "/applications", label: "Applications", thumb: "applications", waiting: true },
  { href: "/inbox", label: "Inbox", thumb: "inbox" },
  { href: "/resume", label: "Resume" },
  { href: "/profile", label: "Profile" },
  { href: "/ai", label: "Your AI" },
];

export const under = (path: string, href: string) => path === href || path.startsWith(`${href}/`);
