import { type JobSearch, jobSearchInput, type Search } from "@/contract/schema";

/** What the job page is looking for: the saved search, or the one in its address, so a search can be kept as a link. */
export interface Wanted {
  title: string[];
  place: string[];
  exclude: string[];
  remote: boolean;
  postedWithinDays: number;
  sort: "relevance" | "newest";
}

export const DAYS = [1, 3, 7, 14, 30];

export function savedSearch(search: Search): Wanted {
  const { titles, places, exclude, remote, postedWithinDays } = search;
  return { title: titles, place: places, exclude, remote, postedWithinDays, sort: "relevance" };
}

/** The search in the address, or null when it names none. What does not fit is left out, never an error. */
export function readSearch(params: URLSearchParams): Wanted | null {
  const words = (name: "title" | "place" | "exclude") => {
    const { success, data } = jobSearchInput.shape[name].safeParse(params.getAll(name).filter((one) => one.trim()));
    return (success && data) || [];
  };
  const days = Number(params.get("postedWithinDays"));
  const names = ["title", "place", "exclude", "remote", "postedWithinDays", "sort"];
  if (!names.some((name) => params.has(name))) return null;
  return {
    title: words("title"),
    place: words("place"),
    exclude: words("exclude"),
    remote: params.get("remote") === "true",
    postedWithinDays: DAYS.includes(days) ? days : 30,
    sort: params.get("sort") === "newest" ? "newest" : "relevance",
  };
}

export function writeSearch(wanted: Wanted): URLSearchParams {
  const params = new URLSearchParams();
  for (const name of ["title", "place", "exclude"] as const) for (const one of wanted[name]) params.append(name, one);
  if (wanted.remote) params.set("remote", "true");
  params.set("postedWithinDays", String(wanted.postedWithinDays));
  if (wanted.sort === "newest") params.set("sort", "newest");
  return params;
}

/** What the server is asked. Empty lists are left out: they would be read as "no such title". */
export function askFor(wanted: Wanted): JobSearch {
  const { title, place, exclude, remote, postedWithinDays, sort } = wanted;
  return {
    ...(title.length > 0 && { title }),
    ...(place.length > 0 && { place }),
    ...(exclude.length > 0 && { exclude }),
    ...(remote && { remote }),
    postedWithinDays,
    sort,
    limit: 50,
  };
}
