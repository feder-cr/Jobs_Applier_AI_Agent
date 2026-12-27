import {
  EMPLOYMENTS,
  FIELDS,
  type JobSearch,
  jobSearchInput,
  LEVELS,
  type Search,
  WORKPLACES,
} from "@/contract/schema";

/** What the job page is looking for: the saved search, or the one in its address, so a search can be kept as a link. */
export interface Wanted extends Omit<Search, "titles" | "places" | "remote"> {
  title: string[];
  place: string[];
  sort: "relevance" | "newest";
}

export const DAYS = [1, 3, 7, 14, 30];

/** No filter at all. The titles, the places, the days and the order are not among them. */
export const NO_FILTERS = {
  workplace: [],
  level: [],
  employment: [],
  field: [],
  payFrom: 0,
  company: [],
  excludeCompany: [],
  exclude: [],
  visa: false,
  noClearance: false,
} satisfies Partial<Wanted>;

/** How many words each list takes, and how long one of them is at most. */
export const LISTS = {
  title: { max: 8, longest: 120 },
  place: { max: 8, longest: 120 },
  exclude: { max: 20, longest: 60 },
  company: { max: 5, longest: 80 },
  excludeCompany: { max: 20, longest: 80 },
} as const;
type List = keyof typeof LISTS;
const NAMES = Object.keys(LISTS) as List[];
const CHOICES = { workplace: WORKPLACES, level: LEVELS, employment: EMPLOYMENTS, field: FIELDS } as const;
const YES = ["visa", "noClearance"] as const;

/** "Remote jobs too" was a box of its own once, and is one still in the terminal and in old links. */
const withRemote = ({ workplace, ...wanted }: Wanted): Wanted => ({
  ...wanted,
  workplace: workplace.length > 0 ? workplace : wanted.place.length > 0 ? [...WORKPLACES] : ["remote"],
});

export function savedSearch({ titles, places, remote, ...search }: Search): Wanted {
  const wanted: Wanted = { ...search, title: titles, place: places, sort: "relevance" };
  return remote ? withRemote(wanted) : wanted;
}

/** What is saved of it. The terminal reads only the "remote" of it. */
export function toSave({ title, place, sort: _, ...wanted }: Wanted): Search {
  return { ...wanted, titles: title, places: place, remote: wanted.workplace.includes("remote") };
}

/** The search in the address, or null when it names none. What does not fit is left out, never an error. */
export function readSearch(params: URLSearchParams): Wanted | null {
  const { shape } = jobSearchInput;
  const names = [...NAMES, ...Object.keys(CHOICES), ...YES, "payFrom", "payCurrency", "remote", "postedWithinDays"];
  if (![...names, "sort"].some((name) => params.has(name))) return null;
  // Each word on its own, so that one that does not fit takes none of the others with it.
  const words = (name: List) =>
    params
      .getAll(name)
      .flatMap((one) => shape[name].safeParse([one]).data ?? [])
      .slice(0, LISTS[name].max);
  const chosen = <One extends string>(name: string, all: readonly One[]) =>
    all.filter((one) => params.getAll(name).includes(one));
  const days = Number(params.get("postedWithinDays"));
  const wanted: Wanted = {
    title: words("title"),
    place: words("place"),
    exclude: words("exclude"),
    company: words("company"),
    excludeCompany: words("excludeCompany"),
    workplace: chosen("workplace", WORKPLACES),
    level: chosen("level", LEVELS),
    employment: chosen("employment", EMPLOYMENTS),
    field: chosen("field", FIELDS),
    payFrom: shape.payFrom.catch(0).parse(Number(params.get("payFrom"))) ?? 0,
    payCurrency: shape.payCurrency.catch("USD").parse(params.get("payCurrency") ?? "USD") ?? "USD",
    visa: params.get("visa") === "true",
    noClearance: params.get("noClearance") === "true",
    postedWithinDays: DAYS.includes(days) ? days : 30,
    sort: params.get("sort") === "newest" ? "newest" : "relevance",
  };
  return params.get("remote") === "true" ? withRemote(wanted) : wanted;
}

export function writeSearch(wanted: Wanted): URLSearchParams {
  const params = new URLSearchParams();
  for (const name of NAMES) for (const one of wanted[name]) params.append(name, one);
  // In one order, whichever was ticked first, so that the same search is the same address.
  for (const [name, all] of Object.entries(CHOICES)) {
    const ticked: readonly string[] = wanted[name as keyof typeof CHOICES];
    for (const one of all) if (ticked.includes(one)) params.append(name, one);
  }
  if (wanted.payFrom > 0) {
    params.set("payFrom", String(wanted.payFrom));
    params.set("payCurrency", wanted.payCurrency);
  }
  for (const name of YES) if (wanted[name]) params.set(name, "true");
  params.set("postedWithinDays", String(wanted.postedWithinDays));
  if (wanted.sort === "newest") params.set("sort", "newest");
  return params;
}

/** What the server is asked. What asks for nothing is left out: an empty list would be read as "no such title". */
export function askFor({ postedWithinDays, sort, payFrom, payCurrency, ...wanted }: Wanted): JobSearch {
  const asked = Object.entries(wanted).filter(([, value]) => (Array.isArray(value) ? value.length > 0 : value));
  return {
    ...Object.fromEntries(asked),
    ...(payFrom > 0 && { payFrom, payCurrency }),
    postedWithinDays,
    sort,
    limit: 50,
  };
}

/** Whether both find the same jobs, in whatever order. The order is not kept with a search. */
export const isSameSearch = (one: Wanted, other: Wanted) =>
  writeSearch({ ...one, sort: "relevance" }).toString() === writeSearch({ ...other, sort: "relevance" }).toString();

/** What someone typed as their pay a year: "80,000", "$80k", "80.000", "80,000.00", "1.2m". 0 when it says nothing. */
export function payIn(typed: string): number {
  const [, digits = "", unit = ""] = /([\d.,'’\s]*\d)\s*((?:k|m)(?![a-z]))?/i.exec(typed) ?? [];
  // One or two digits after the last point or comma are cents, or a part of a thousand. Three are thousands.
  const [, whole = "", part = ""] = /^(.*?)(?:[.,](\d{1,2}))?$/.exec(digits.replace(/[\s'’]/g, "")) ?? [];
  const said = Number(`${whole.replace(/\D/g, "")}.${part}`) || 0;
  // Nobody means 80 a year.
  const times = /m/i.test(unit) ? 1_000_000 : unit || said < 1000 ? 1000 : 1;
  return Math.min(Math.round(said * times), 100_000_000);
}
