// How often one person, or one visitor who has not signed in, may ask. Windows are fixed: the first request opens one,
// and the count starts again when it ends.
import { isIPv6 } from "node:net";
import type { Visitor } from "../contract/api";
import { ApiError } from "../contract/errors";
import { db } from "./db";

const HOUR = 60 * 60;
const DAY = 24 * 60 * 60;

interface Limit {
  max: number;
  seconds: number;
  /** What the refusal says, where "too many requests" would not tell what there was too much of. */
  code?: string;
  words?: string;
}

const TOO_MANY_CODES = { code: "too_many_codes", words: "Too many codes were sent to this email." };
const TOO_MANY_PEOPLE = { code: "sign_up_limit", words: "Too many people signed up from here." };

const LIMITS = {
  person: { max: 300, seconds: 60 },
  // What was not kept from someone else's asking. The API has 60 searches and 240 jobs a minute, for everyone together.
  search: { max: 12, seconds: 60, words: "You searched a lot in a short time." },
  job: { max: 40, seconds: 60, words: "You opened many jobs in a short time." },
  // Jobs, however they are spread over calls. It has 120 requests a minute for what everyone sends.
  jobs_sent: { max: 50, seconds: 60, words: "You applied to many jobs in a short time." },
  jobs_sent_today: { max: 200, seconds: DAY, words: "You applied to many jobs today." },
  resume: { max: 60, seconds: 60 }, // drawing one or reading one, which keeps the server busy
  upload: { max: 10, seconds: 60 }, // a file nobody has read yet can be made to take seconds
  sign_in_start: { max: 20, seconds: HOUR },
  sign_in_start_nearby: { max: 60, seconds: HOUR },
  sign_in_verify: { max: 60, seconds: HOUR },
  // The first is for one mailbox and one network, so that a stranger who asks for codes leaves some for its owner.
  code: { max: 5, seconds: HOUR, ...TOO_MANY_CODES },
  code_to_mailbox: { max: 10, seconds: HOUR, ...TOO_MANY_CODES },
  code_to_anyone: { max: 1000, seconds: HOUR, words: "Too many people are signing in right now." },
  new_person: { max: 10, seconds: DAY, ...TOO_MANY_PEOPLE },
  new_person_nearby: { max: 30, seconds: DAY, ...TOO_MANY_PEOPLE },
  new_person_of_domain: {
    max: 20,
    seconds: DAY,
    code: "sign_up_limit",
    words: "Too many people signed up with an email like yours.",
  },
  inbox_opened: { max: 30, seconds: 60 }, // by everyone together: reading mail shares its limit with applying
  checkout: { max: 20, seconds: HOUR, words: "You opened the checkout many times." },
  payment_read: { max: 1, seconds: 3 }, // while a page and a terminal wait for the same payment
  ai_key: { max: 20, seconds: HOUR }, // each one is tried at its provider
  link_start: { max: 20, seconds: HOUR },
  link_code: { max: 10, seconds: 600 }, // five tries, each one looked up and then approved
} satisfies Record<string, Limit>;

type LimitName = keyof typeof LIMITS;

/** Counts one request by `who`, a person's id or a visitor's `ip`, and refuses it when it is one too many. */
export async function countAgainst(limit: LimitName, who: string, times = 1): Promise<void> {
  const retryAfterSeconds = await waitFor(limit, who, times);
  if (retryAfterSeconds === 0) return;
  const { code = "rate_limited", words = "Too many requests." }: Limit = LIMITS[limit];
  throw new ApiError(429, code, `${words} Try again in ${inWords(retryAfterSeconds)}.`, { retryAfterSeconds });
}

/** Counts one, and says how many seconds to wait when it was one too many: 0 when it was not. */
export async function waitFor(limit: LimitName, who: string, times = 1): Promise<number> {
  const { max, seconds } = LIMITS[limit];
  const { rows } = await db().query<{ count: number; left: number }>(
    `INSERT INTO rate_limits AS now_open (key, count, ends_at) VALUES ($1, $3, now() + make_interval(secs => $2))
     ON CONFLICT (key) DO UPDATE SET
       count = CASE WHEN now_open.ends_at > now() THEN now_open.count + $3 ELSE $3 END,
       ends_at = CASE WHEN now_open.ends_at > now() THEN now_open.ends_at ELSE excluded.ends_at END
     RETURNING count, ceil(extract(epoch FROM ends_at - now()))::int AS left`,
    [`${limit}:${who}`, seconds, times],
  );
  const window = rows[0];
  return window && window.count > max ? Math.max(1, window.left) : 0;
}

/** For what was counted and then did not happen. */
export async function uncount(limit: LimitName, who: string): Promise<void> {
  await db().query("UPDATE rate_limits SET count = count - 1 WHERE key = $1", [`${limit}:${who}`]);
}

function inWords(seconds: number): string {
  if (seconds > 5400) return `${Math.ceil(seconds / 3600)} hours`;
  if (seconds > 90) return `${Math.ceil(seconds / 60)} minutes`;
  return seconds === 1 ? "1 second" : `${seconds} seconds`;
}

/**
 * The visitor a request comes from, by the one header a client cannot write itself: Vercel, where this site runs, sets
 * it on every request. Behind any other server, that server has to set it and drop the one it was sent, or each visitor
 * can name their own address. Without it all visitors count as one.
 */
export function visitorOf(headers: { get(name: string): string | null }): Visitor {
  return { ip: networkOf(headers.get("x-vercel-forwarded-for")?.split(",")[0]?.trim() || "unknown") };
}

/** Someone who rents one server gets a /48 of IPv6 as easily: 65,536 visitors. An IPv4 address is its own. */
export const nearby = ({ ip }: Visitor) => ip.replace(/^((?:[\da-f]+:){3}).*/, "$1:/48");

/** One home or office holds a whole /64 of IPv6 addresses, so those count as one visitor. */
function networkOf(ip: string): string {
  if (!isIPv6(ip)) return ip;
  if (ip.includes(".")) return ip.slice(ip.lastIndexOf(":") + 1); // an IPv4 address written as IPv6
  const [head = "", tail] = ip.toLowerCase().split("::");
  const before = head.split(":").filter(Boolean);
  const after = tail?.split(":").filter(Boolean) ?? [];
  const groups = [...before, ...Array(8 - before.length - after.length).fill("0"), ...after];
  return `${groups
    .slice(0, 4)
    .map((group) => Number.parseInt(group, 16).toString(16))
    .join(":")}::/64`;
}
