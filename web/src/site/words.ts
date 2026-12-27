import type { Application, Job } from "@/contract/schema";

export type Tone = "working" | "waiting" | "done" | "unsure" | "failed" | "never";

/** One application's state in a few words. A state this version does not know reads as work in progress. */
export function statusWords(app: Pick<Application, "status" | "review" | "confirmed">): { words: string; tone: Tone } {
  switch (app.status) {
    case "needs_review":
      return { words: "Ready to review", tone: "waiting" };
    case "needs_answers":
      return { words: "Needs your answers", tone: "waiting" };
    case "sent":
      return { words: app.confirmed ? "Sent and confirmed" : "Sent", tone: "done" };
    case "not_confirmed":
      return { words: "May have arrived", tone: "unsure" };
    case "failed":
      return { words: "Not sent", tone: "failed" };
    default:
      return { words: app.review ? "Working on the form" : "Sending", tone: "working" };
  }
}

/** Why one was not sent, in the few words a row has room for. The page of the application has the whole sentence. */
const WHY: Record<string, string> = {
  job_closed: "Job closed",
  already_applied: "Applied before",
  missing_candidate_fields: "Details missing",
  missing_fields: "Details missing",
  invalid_candidate: "Check your details",
  answer_rejected: "Answer not taken",
  screened_out: "Screened out",
  sandbox_declined: "Screened out",
  employer_account_required: "Needs an account",
  employer_account_exists: "Sign in there",
  employer_verification_failed: "Email not confirmed",
  email_code_not_received: "Code did not arrive",
  identity_verification_required: "Asks for your ID",
  assessment_required: "Asks for a test",
  manual_step_required: "Needs you there",
  upload_required: "Asks for a document",
  resume_upload_failed: "Resume not taken",
  invalid_resume: "Resume not read",
  bot_protection: "Stopped by the site",
  site_unavailable: "Site did not answer",
  application_limit_reached: "Limit reached",
  unsupported_listing: "Not possible here",
  unsupported_screening_fields: "Asks for an ID",
  review_rejected: "You said no",
  review_expired: "Not read in time",
  answers_expired: "Not answered in time",
  application_held: "On hold",
  cancelled: "Cancelled",
};
export const whyNot = (reason: string) => WHY[reason] ?? "Not sent";

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;
}

/** $6, $0.06, $9.50. */
export function dollars(cents: number): string {
  const whole = cents % 100 === 0;
  return (cents / 100).toLocaleString("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: whole ? 0 : 2,
  });
}

/** How long ago, or how long until, in one unit: "now", "12 min", "3 h", "5 d", then the date. */
export function roughly(iso: string, now: number): string {
  const minutes = Math.round(Math.abs(now - Date.parse(iso)) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h`;
  if (minutes < 31 * 24 * 60) return `${Math.round(minutes / 1440)} d`;
  return new Date(iso).toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });
}

const WAYS = { remote: "(?:fully |100% )?remote", hybrid: "hybrid", onsite: "on[\\s\\p{Pd}]?site" };
const BETWEEN = "(?:\\s*[,;:|/]\\s*|\\s+\\p{Pd}+\\s*|\\p{Pd}\\s+)";
const NO_PLACE = new RegExp(`^(?:(?:${Object.values(WAYS).join("|")}|or|and)(?:[\\s,;:|/&()\\p{Pd}]+|$))+$`, "iu");
const WORKPLACE = { remote: "Remote", hybrid: "Hybrid", onsite: "On site" };

/** "Berlin, Germany and 2 more", with the way of working when it adds something. */
export function placeWords(job: Pick<Job, "locations" | "workplace">): string {
  const [first, ...rest] = job.locations;
  const place = first ? (rest.length > 0 ? `${first} and ${rest.length} more` : first) : "";
  const way = job.workplace ? WORKPLACE[job.workplace] : "";
  if (!place) return way;
  return way && !place.toLowerCase().includes(way.toLowerCase()) ? `${place}, ${way.toLowerCase()}` : place;
}

/** The same in two parts, for where each has a sign of its own: what is said by one is not said again by the other. */
export function whereWords({
  locations,
  workplace,
}: Pick<Job, "locations" | "workplace">): Record<"place" | "way", string> {
  const way = workplace ? WORKPLACE[workplace] : "";
  const places = workplace ? locations.map((place) => onlyPlace(place, WAYS[workplace])) : locations;
  const [first, ...rest] = [...new Set(places)].filter(Boolean);
  return { way, place: first ? (rest.length > 0 ? `${first} and ${rest.length} more` : first) : "" };
}

/** Europe of "Remote, Europe", and US of "Remote (US)". What cannot be taken apart, as "Remote or New York", stays. */
const onlyPlace = (place: string, way: string) =>
  place
    .replace(NO_PLACE, "")
    .replace(new RegExp(`^${way}\\s*\\(([^()]*)\\)$`, "iu"), "$1")
    .replace(new RegExp(`^${way}${BETWEEN}|(?:${BETWEEN}${way}|\\s*\\(${way}\\))$`, "iu"), "");

/** "PM" for Pell & Marlow, "N" for Northwind, and the sign itself for a name of signs. */
export const initials = (name: string) =>
  (name.match(/[\p{L}\p{N}]+/gu) ?? [name.trim()])
    .slice(0, 2)
    .map((word) => [...word][0]?.toUpperCase())
    .join("");

export function fileSize(bytes: number): string {
  return bytes < 1024 * 1024 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
