import { expect, test } from "bun:test";
import { jobSearchInput } from "@/contract/schema";
import { askFor, readSearch, savedSearch, type Wanted, writeSearch } from "./job-search";

const wanted: Wanted = {
  title: ["Baker", "Pastry chef"],
  place: ["Lyon", "Côte d’Azur"],
  exclude: ["night"],
  remote: true,
  postedWithinDays: 7,
  sort: "newest",
};

test("a search survives being kept as a link", () => {
  expect(readSearch(new URLSearchParams(writeSearch(wanted).toString()))).toEqual(wanted);
  const plain = { ...wanted, title: [], place: [], exclude: [], remote: false, sort: "relevance" as const };
  expect(readSearch(writeSearch(plain))).toEqual(plain);
});

test("an address without a search opens the saved one, not an empty one", () => {
  expect(readSearch(new URLSearchParams("job=job_1"))).toBeNull();
});

test("what does not fit is left out of the search and never breaks the page", () => {
  const read = readSearch(
    new URLSearchParams([
      ["title", "x"],
      ["place", " "],
      ["remote", "yes"],
      ["postedWithinDays", "9999"],
      ["sort", "salary"],
    ]),
  );
  expect(read).toEqual({ title: [], place: [], exclude: [], remote: false, postedWithinDays: 30, sort: "relevance" });
});

test("what is asked of the server fits the contract, without empty lists", () => {
  expect(jobSearchInput.parse(askFor(wanted))).toMatchObject({ title: wanted.title, remote: true });
  const saved = savedSearch({ titles: [], places: [], remote: false, exclude: [], postedWithinDays: 14 });
  expect(askFor(saved)).toEqual({ postedWithinDays: 14, sort: "relevance", limit: 50 });
});
