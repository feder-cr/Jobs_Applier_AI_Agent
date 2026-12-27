// Checks what people type about themselves and about the jobs they want, and says in words what does not fit.
import { ApiError } from "../contract/errors";
import { type Details, type ProfilePatch, type Search, WORKPLACES } from "../contract/schema";
import { countryName, NO_POSTAL_CODES, ZIP_COUNTRIES } from "./places";
import { cleanLine } from "./text";

export const EMPTY_SEARCH: Search = {
  titles: [],
  places: [],
  remote: false,
  exclude: [],
  postedWithinDays: 14,
  workplace: [],
  level: [],
  employment: [],
  field: [],
  payFrom: 0,
  payCurrency: "USD",
  company: [],
  excludeCompany: [],
  visa: false,
  noClearance: false,
};

export const emptyDetails = (email: string): Details => ({
  firstName: "",
  lastName: "",
  email,
  phone: "",
  country: "US",
  postalCode: "",
  city: null,
  state: null,
  linkedin: null,
  github: null,
  website: null,
  workAuthorizations: [],
});

/** Whether an application can be sent with them. */
export function complete({ firstName, lastName, phone, country, postalCode }: Details): boolean {
  return Boolean(firstName && lastName && phone && country && (postalCode || NO_POSTAL_CODES.has(country)));
}

export const isEmail = (text: string) => text.length <= 254 && /^[^\s@]+@[^\s@]+\.[^\s@.]+$/.test(text);

type Problems = Record<string, string>;

/** The profile with the patch in it. What is empty is fine: it is missing, not wrong. */
export function patched(now: { details: Details; search: Search }, patch: ProfilePatch) {
  const problems: Problems = {};
  const details = patch.details ? patchDetails(now.details, patch.details, problems) : now.details;
  const search = patch.search ? patchSearch(now.search, patch.search, problems) : now.search;
  if (Object.keys(problems).length > 0) {
    throw new ApiError(422, "invalid_details", "Some of this does not fit. Check the marked fields.", {
      fields: problems,
    });
  }
  return { details, search };
}

function patchDetails(now: Details, patch: Partial<Details>, problems: Problems): Details {
  const next = { ...now };
  const wrong = (field: string, words: string) => {
    problems[`details.${field}`] = words;
  };
  for (const field of ["firstName", "lastName", "email", "phone", "country", "postalCode"] as const) {
    if (patch[field] !== undefined) next[field] = cleanLine(patch[field]);
  }
  for (const field of ["city", "state"] as const) {
    if (patch[field] !== undefined) next[field] = cleanLine(patch[field] ?? "") || null;
  }
  for (const field of ["firstName", "lastName", "city", "state"] as const) {
    if ((next[field] ?? "").length > 100) wrong(field, "This is too long.");
  }
  if (next.email && !isEmail(next.email)) wrong("email", "This does not look like an email address.");

  const digits = next.phone.replace(/\D/g, "").length;
  if (next.phone && !/^[+\d\s().\-/]+$/.test(next.phone)) wrong("phone", "Use digits only, like +1 312 555 0123.");
  else if (next.phone && (digits < 7 || digits > 15)) wrong("phone", "This number is too short or too long.");

  next.country = next.country.toUpperCase();
  if (next.country && !countryName(next.country)) wrong("country", "Choose a country.");
  if (next.postalCode && ZIP_COUNTRIES.has(next.country) && !/^\d{5}(-\d{4})?$/.test(next.postalCode)) {
    wrong("postalCode", "A ZIP code has 5 digits, like 60616.");
  } else if (next.postalCode.length > 20) wrong("postalCode", "This is too long.");

  for (const [field, home] of Object.entries(LINKS) as [keyof typeof LINKS, string | null][]) {
    const typed = patch[field];
    if (typed === undefined) continue;
    next[field] = typed?.trim() ? webAddress(typed, home) : null;
    if (typed?.trim() && !next[field]) {
      wrong(field, home ? `Paste the address of your profile on ${home}.` : "This is not a web address.");
    }
  }

  if (patch.workAuthorizations) {
    next.workAuthorizations = patch.workAuthorizations.map((one) => ({ ...one, country: one.country.toUpperCase() }));
    const countries = next.workAuthorizations.map(({ country }) => country);
    if (countries.some((code) => !countryName(code))) wrong("workAuthorizations", "Choose a country for each line.");
    else if (new Set(countries).size < countries.length) wrong("workAuthorizations", "Name each country once.");
    else if (countries.length > 25) wrong("workAuthorizations", "25 countries at most.");
  }
  return next;
}

const LINKS = { linkedin: "linkedin.com", github: "github.com", website: null };

/** "linkedin.com/in/jane" as a whole address, or null when it is none, or not on the site it should be on. */
export function webAddress(typed: string, home: string | null): string | null {
  const address = /^https?:\/\//i.test(typed.trim()) ? typed.trim() : `https://${typed.trim()}`;
  if (address.length > 300 || /\s/.test(address) || !URL.canParse(address)) return null;
  const { hostname, pathname, username, href } = new URL(address);
  if (username || !/^[^.].*\.[a-z\d-]{2,}$/i.test(hostname)) return null;
  if (home && ((hostname !== home && !hostname.endsWith(`.${home}`)) || pathname === "/")) return null;
  return pathname === "/" ? href.replace(/\/$/, "") : href;
}

function patchSearch(now: Search, patch: Partial<Search>, problems: Problems): Search {
  type Words = "titles" | "places" | "exclude" | "company" | "excludeCompany";
  const words = (field: Words, most: number, shortest: number, longest: number) => {
    const typed = patch[field];
    if (!typed) return now[field];
    const lines: string[] = [];
    for (const line of typed.map(cleanLine)) {
      if (line && !lines.some((kept) => kept.toLowerCase() === line.toLowerCase())) lines.push(line);
    }
    if (lines.length > most) problems[`search.${field}`] = `${most} at most.`;
    else if (lines.some((line) => line.length < shortest || line.length > longest)) {
      problems[`search.${field}`] = "One of these is too short or too long.";
    }
    return lines;
  };
  const postedWithinDays = patch.postedWithinDays ?? now.postedWithinDays;
  if (postedWithinDays < 1 || postedWithinDays > 30) problems["search.postedWithinDays"] = "From 1 to 30 days.";
  const chosen = <One>(now: One[], next: One[] | undefined) => [...new Set(next ?? now)];
  return {
    titles: words("titles", 8, 2, 120),
    places: words("places", 8, 2, 120),
    exclude: words("exclude", 20, 1, 60),
    postedWithinDays,
    ...waysOf(now, patch),
    level: chosen(now.level, patch.level),
    employment: chosen(now.employment, patch.employment),
    field: chosen(now.field, patch.field),
    payFrom: patch.payFrom ?? now.payFrom,
    payCurrency: patch.payCurrency ?? now.payCurrency,
    company: words("company", 5, 2, 80),
    excludeCompany: words("excludeCompany", 20, 2, 80),
    visa: patch.visa ?? now.visa,
    noClearance: patch.noClearance ?? now.noClearance,
  };
}

/** The terminal says only "remote jobs too", and the site names each way of working. What one of them says holds for both. */
function waysOf(now: Search, patch: Partial<Search>): Pick<Search, "remote" | "workplace"> {
  if (patch.workplace) {
    const workplace = [...new Set(patch.workplace)];
    return { workplace, remote: patch.remote ?? workplace.includes("remote") };
  }
  const { remote = now.remote } = patch;
  const { workplace } = now;
  if (patch.remote === undefined || workplace.length === 0 || remote === workplace.includes("remote")) {
    return { remote, workplace };
  }
  if (remote) return { remote, workplace: [...workplace, "remote"] };
  // With all of them ticked, the remote ones were beside those in the places. Without them, that is no filter.
  return { remote, workplace: workplace.length < WORKPLACES.length ? workplace.filter((way) => way !== "remote") : [] };
}
