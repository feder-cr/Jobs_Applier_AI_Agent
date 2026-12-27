import { expect, test } from "bun:test";
import { jobSearchInput } from "@/contract/schema";
import { EMPTY_SEARCH, patched } from "@/server/details";
import { emptyProfile } from "./fake/people";
import { askFor, NO_FILTERS, readSearch, savedSearch, toSave, type Wanted, writeSearch } from "./job-search";

const plain: Wanted = {
  ...NO_FILTERS,
  title: [],
  place: [],
  payCurrency: "USD",
  postedWithinDays: 7,
  sort: "relevance",
};
const wanted: Wanted = {
  title: ["Baker", "Pastry chef"],
  place: ["Lyon", "Côte d’Azur"],
  exclude: ["night"],
  workplace: ["remote", "hybrid"],
  level: ["entry", "mid"],
  employment: ["full_time"],
  field: ["operations", "healthcare"],
  payFrom: 32_000,
  payCurrency: "EUR",
  company: ["Maison Example"],
  excludeCompany: ["Bakery & Co, Ltd"],
  visa: true,
  noClearance: true,
  postedWithinDays: 7,
  sort: "newest",
};
const read = (address: string) => readSearch(new URLSearchParams(address));

test("a search survives being kept as a link", () => {
  expect(read(writeSearch(wanted).toString())).toEqual(wanted);
  expect(readSearch(writeSearch(plain))).toEqual(plain);
});

test("a search survives being saved", () => {
  const { details, search } = emptyProfile("ada@example.com");
  const saved = patched({ details, search }, { search: toSave(wanted) }).search;
  expect(savedSearch(saved)).toEqual({ ...wanted, sort: "relevance" });
});

test("the same search is the same address, whichever was ticked first", () => {
  const other: Wanted = { ...wanted, workplace: ["hybrid", "remote"], level: ["mid", "entry"] };
  expect(writeSearch(other).toString()).toBe(writeSearch(wanted).toString());
});

test("an address without a search opens the saved one, not an empty one", () => {
  expect(read("job=job_1")).toBeNull();
});

test("what does not fit is left out of the search and never breaks the page", () => {
  const address =
    "title=x&place=+&workplace=moon&level=mid&level=boss&payFrom=-5&payCurrency=XXX&company=a&visa=maybe" +
    "&remote=yes&postedWithinDays=9999&sort=salary";
  expect(read(address)).toEqual({ ...plain, level: ["mid"], postedWithinDays: 30 });
  expect(read("payFrom=lots")?.payFrom).toBe(0);
});

test("remote jobs too, as it was saved before there were filters", () => {
  const remote = { ...EMPTY_SEARCH, titles: ["Baker"], remote: true };
  // Beside a place it meant any job there and every remote one. Alone it could only mean remote jobs.
  expect(savedSearch({ ...remote, places: ["Lyon"] }).workplace).toEqual(["remote", "hybrid", "onsite"]);
  expect(savedSearch(remote).workplace).toEqual(["remote"]);
  expect(savedSearch({ ...remote, workplace: ["remote", "hybrid"] }).workplace).toEqual(["remote", "hybrid"]);
  expect(read("place=Lyon&remote=true&postedWithinDays=7")?.workplace).toHaveLength(3);
});

test("what is asked of the server fits the contract, without what asks for nothing", () => {
  expect(jobSearchInput.parse(askFor(wanted))).toMatchObject({ title: wanted.title, level: wanted.level, visa: true });
  expect(askFor(plain)).toEqual({ postedWithinDays: 7, sort: "relevance", limit: 50 });
});
