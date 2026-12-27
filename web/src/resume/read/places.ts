// Where a person or a job is, in the words resumes use.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).

const US_STATES: Record<string, string> = Object.fromEntries(
  "AL Alabama|AK Alaska|AZ Arizona|AR Arkansas|CA California|CO Colorado|CT Connecticut|DE Delaware|DC District of Columbia|FL Florida|GA Georgia|HI Hawaii|ID Idaho|IL Illinois|IN Indiana|IA Iowa|KS Kansas|KY Kentucky|LA Louisiana|ME Maine|MD Maryland|MA Massachusetts|MI Michigan|MN Minnesota|MS Mississippi|MO Missouri|MT Montana|NE Nebraska|NV Nevada|NH New Hampshire|NJ New Jersey|NM New Mexico|NY New York|NC North Carolina|ND North Dakota|OH Ohio|OK Oklahoma|OR Oregon|PA Pennsylvania|RI Rhode Island|SC South Carolina|SD South Dakota|TN Tennessee|TX Texas|UT Utah|VT Vermont|VA Virginia|WA Washington|WV West Virginia|WI Wisconsin|WY Wyoming"
    .split("|")
    .map((state) => [state.slice(3).toLowerCase(), state.slice(0, 2)]),
);
const US_CODES = new Set(Object.values(US_STATES));
const CANADIAN = new Set("AB BC MB NB NL NS NT NU ON PE QC SK YT".split(" "));

/** Country names in English and German, lower case, with their two letters. */
const COUNTRIES = new Map<string, string>();
for (const language of ["de", "en"])
  for (const style of ["short", "long"] as const) {
    const names = new Intl.DisplayNames([language], { type: "region", style, fallback: "none" });
    for (let i = 0; i < 26 * 26; i++) {
      const code = String.fromCharCode(65 + Math.floor(i / 26), 65 + (i % 26));
      const name = names.of(code);
      // Codes of countries that are gone lead to today's: "DD" to "DE".
      if (name) COUNTRIES.set(name.toLowerCase(), new Intl.Locale(`und-${code}`).region ?? code);
    }
  }
for (const [code, names] of Object.entries({
  US: "usa|us|u.s|u.s.|u.s.a|u.s.a.|united states of america|america",
  GB: "uk|u.k|u.k.|great britain|england|scotland|wales|northern ireland",
  NL: "the netherlands|holland",
  CZ: "czech republic",
  TR: "turkey|türkiye",
  KR: "korea|republic of korea",
  AE: "uae|u.a.e.",
  RU: "russia",
  CI: "ivory coast",
}))
  for (const name of names.split("|")) COUNTRIES.set(name, code);
const CODES = new Set(COUNTRIES.values());

const NOWHERE = /^(remote|hybrid|worldwide)$/i;
const CITY = /^\p{Lu}[\p{L}.'-]*( \p{Lu}[\p{L}.'-]*){0,2}$/u;
const REGION = /^[A-Z]{2}$/;
const isState = (text: string) => US_STATES[text.toLowerCase()] !== undefined;
const isCountry = (text: string) => COUNTRIES.has(text.toLowerCase());

/** "Co.", "LLP", "BV": the company's own, not a city. As the law writes them, so the towns As and Spa stay places. */
const LEGAL =
  /^(Inc|INC|Ltd|LTD|LLC|LLP|LP|PLC|Plc|Co|CO|Corp|CORP|GmbH|AG|SA|S\.A|SAS|SARL|SRL|SpA|S\.p\.A|BV|B\.V|NV|N\.V|AB|AS|A\/S|Oy|Pty|PTY|Pvt|PVT|Pte|PTE|KK|Limited|LIMITED|Incorporated)\.?$/;

/** "Germany", "UK", "TX", "Remote": a place on its own, never half a name. */
export const isPlaceWord = (word: string): boolean => isCountry(word) || NOWHERE.test(word) || REGION.test(word);

/** "Austin, TX", "Berlin, Germany", "Remote": a place and nothing else. */
export const isPlace = (text: string): boolean => {
  if (NOWHERE.test(text) || isCountry(text)) return true;
  const [city = "", ...rest] = text.split(",").map((part) => part.trim());
  const last = rest.at(-1) ?? "";
  if (rest.length === 2) return CITY.test(city) && isCountry(last);
  return rest.length === 1 && CITY.test(city) && (REGION.test(last) || isState(last) || isCountry(last));
};

/** The company and its place on one line: "Acme, Austin, TX, USA", "Acme — Austin, TX", "Acme | Remote". */
export const splitPlace = (line: string, company: RegExp): { name: string; location: string } | undefined => {
  const own = (part: string) => company.test(part) || LEGAL.test(part);
  const dashed = /^(.+?)\s+[—–|]\s+([^—–|]+)$/.exec(line);
  if (dashed?.[1] && dashed[2] && isPlace(dashed[2].trim())) return { name: dashed[1], location: dashed[2].trim() };
  const parts = line.split(",").map((part) => part.trim());
  const at = (i: number) => parts[i] ?? "";
  const last = parts.length - 1;
  let from = last;
  if (last >= 2 && REGION.test(at(last)) && !isCountry(at(last))) {
    // "Acme, Austin, TX", not "Acme, Inc., NY".
    if (company.test(at(last - 1))) return undefined;
    from = last - 1;
  } else if (last >= 1 && (isCountry(at(last)) || NOWHERE.test(at(last)))) {
    // Up to a state and a city before the country. Before the US, "CO" is Colorado, not a company's.
    const state = at(from - 1);
    const us = COUNTRIES.get(at(last).toLowerCase()) === "US";
    if (from > 1 && (us ? REGION.test(state) || isState(state) : REGION.test(state) && !LEGAL.test(state))) from -= 1;
    if (from > 1 && CITY.test(at(from - 1)) && !own(at(from - 1))) from -= 1;
    // A town alone could be the end of a name, but not after "GmbH".
  } else if (last !== 1 || !LEGAL.test(at(0).split(" ").at(-1) ?? "") || own(at(1)) || !CITY.test(at(1)))
    return undefined;
  const name = parts.slice(0, from).join(", ");
  return /\p{L}/u.test(name) ? { name, location: parts.slice(from).join(", ") } : undefined;
};

/** "Austin, TX" as its parts. A country is named only when the words say which. */
export const locationOf = (
  text: string | undefined,
): { city: string | null; region: string | null; countryCode: string | null } => {
  const parts = (text ?? "").split(",").map((part) => part.trim());
  if (!parts[0] || NOWHERE.test(parts[0])) return { city: null, region: null, countryCode: null };
  const last = parts.length > 1 || isCountry(parts[0]) ? (parts.at(-1) ?? "") : "";
  const state = US_STATES[last.toLowerCase()] ?? (US_CODES.has(last) ? last : undefined);
  // "Berlin, DE" and "Paris, CA" could be either: a state is the usual meaning, and the person is asked to check.
  if (state) return { city: parts[0], region: state, countryCode: "US" };
  if (CANADIAN.has(last)) return { city: parts[0], region: last, countryCode: "CA" };
  const countryCode = COUNTRIES.get(last.toLowerCase()) ?? (CODES.has(last) ? last : null);
  const words = countryCode ? parts.slice(0, -1) : parts;
  const region = words.length > 1 ? (words.at(-1) ?? null) : null;
  return { city: words[0] ?? null, region: region && (US_STATES[region.toLowerCase()] ?? region), countryCode };
};
