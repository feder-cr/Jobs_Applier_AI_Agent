// The API answers one particular search at a time. A person wants several titles in several places, so their wish becomes
// a list of searches, the most telling ones first.
import type { Search } from "../contract/schema";
import { findPlace, type Where } from "./places";
import type { CatalogJobsQuery } from "./tsenta/client";

export interface Wish extends Search {
  sort: "relevance" | "newest";
}

/** One search of the plan, and the words of its place when nobody here knows them. */
export interface Step {
  query: CatalogJobsQuery;
  unknownPlace: string | null;
}

/** Without a title or a city the API asks for a level, so all of them are read. */
const LEVELS = ["MID_LEVEL", "EXPERIENCED", "ENTRY_LEVEL", "INTERNSHIP"] as const;

export function planOf({ titles, places, remote, postedWithinDays, sort }: Wish): Step[] {
  const where = placesOf(places, remote);
  const steps = new Map<string, Step & { order: number }>();
  const add = (query: CatalogJobsQuery, unknownPlace: string | null, order: number) => {
    const key = JSON.stringify(query).toLowerCase();
    if (!steps.has(key)) steps.set(key, { query, unknownPlace, order });
  };
  for (const [placeAt, { place, unknown }] of where.entries()) {
    const common = { ...place, canApply: true, postedWithinDays };
    for (const [titleAt, q] of titles.entries()) add({ q, sort, ...common }, unknown, titleAt + placeAt);
    if (titles.length > 0) continue;
    if (place.city || place.state) add(common, unknown, placeAt);
    else for (const [at, jobType] of LEVELS.entries()) add({ jobType, ...common }, unknown, placeAt + at);
  }
  // Their first title in their first place, then what is one step away from it, and so on.
  return [...steps.values()].sort((a, b) => a.order - b.order);
}

function placesOf(places: string[], remote: boolean): { place: Where; unknown: string | null }[] {
  const found = places.map((words) => {
    const { where, known } = findPlace(words);
    return { place: where, unknown: known ? null : words };
  });
  if (remote) {
    const countries = new Set(found.map(({ place }) => place.country));
    if (found.length === 0) countries.add(undefined);
    for (const country of countries) {
      // Someone who named the whole country has its remote jobs already.
      const whole = found.some(({ place }) => place.country === country && Object.keys(place).length === 1);
      if (!whole) found.push({ place: { ...(country && { country }), workplaceType: "REMOTE" }, unknown: null });
    }
  }
  return found.length > 0 ? found : [{ place: {}, unknown: null }];
}
