import { expect, test } from "bun:test";
import { countryName, findPlace } from "./places";

const where = (words: string) => findPlace(words).where;

test("cities, states and countries in the words people use", () => {
  expect(where("Berlin")).toEqual({ country: "DE", city: "Berlin" });
  expect(where("MÜNCHEN")).toEqual({ country: "DE", city: "Munich" });
  expect(where("NYC")).toEqual({ country: "US", city: "New York" });
  expect(where("New York")).toEqual({ country: "US", city: "New York" });
  expect(where("St Louis")).toEqual({ country: "US", city: "St. Louis" });
  expect(where("Texas")).toEqual({ country: "US", state: "TX" });
  expect(where("Georgia")).toEqual({ country: "US", state: "GA" });
  expect(where("Washington, D.C.")).toEqual({ country: "US", state: "DC", city: "Washington" });
  expect(where("ontario")).toEqual({ country: "CA", state: "ON" });
  expect(where("Scotland")).toEqual({ country: "GB", state: "Scotland" });
  for (const words of ["USA", "U.S.", "United States", "us"]) expect(where(words)).toEqual({ country: "US" });
  for (const words of ["UK", "United Kingdom", "Britain"]) expect(where(words)).toEqual({ country: "GB" });
  expect(where("Deutschland")).toEqual({ country: "DE" });
  expect(where("Türkiye")).toEqual({ country: "TR" });
  expect(where("Singapore")).toEqual({ country: "SG" });
});

test("a city with where it is", () => {
  expect(where("Austin, TX")).toEqual({ country: "US", state: "TX", city: "Austin" });
  expect(where("Paris, Texas")).toEqual({ country: "US", state: "TX", city: "Paris" });
  expect(where("Paris, France")).toEqual({ country: "FR", city: "Paris" });
  expect(where("London, Ontario, Canada")).toEqual({ country: "CA", state: "ON", city: "London" });
  expect(where("Munich, Bavaria, Germany")).toEqual({ country: "DE", city: "Munich" });
  expect(where("Regensburg, Germany")).toEqual({ country: "DE", city: "Regensburg" });
  expect(findPlace("Regensburg, Germany").known).toBe(true);
});

test("two places in one are not known, so that nobody gets the jobs of one of them without a word", () => {
  for (const words of ["Berlin, Munich", "London, Paris", "Germany, Austria"]) {
    expect([words, findPlace(words).known]).toEqual([words, false]);
  }
  for (const words of [
    "New York, New York",
    "Paris, Texas",
    "Brooklyn, New York",
    "Singapore, Singapore",
    "Tbilisi, Georgia",
  ]) {
    expect([words, findPlace(words).known]).toEqual([words, true]);
  }
});

test("a code is a country or a state, and the city says which", () => {
  expect(where("Berlin, DE")).toEqual({ country: "DE", city: "Berlin" });
  expect(where("Dover, DE")).toEqual({ country: "US", state: "DE", city: "Dover" });
  expect(where("Bangalore, IN")).toEqual({ country: "IN", city: "Bengaluru" });
  expect(where("Gary, IN")).toEqual({ country: "US", state: "IN", city: "Gary" });
  expect(where("Delft, NL")).toEqual({ country: "NL", city: "Delft" });
});

test("remote, alone and with a place", () => {
  expect(where("remote")).toEqual({ workplaceType: "REMOTE" });
  expect(where("Remote, Germany")).toEqual({ country: "DE", workplaceType: "REMOTE" });
  expect(where("Remote - US")).toEqual({ country: "US", workplaceType: "REMOTE" });
  expect(where("Germany (remote)")).toEqual({ country: "DE", workplaceType: "REMOTE" });
  expect(where("anywhere")).toEqual({});
});

test("a word nobody knows is tried as a city, as it was written", () => {
  expect(findPlace("Atlantis")).toEqual({ where: { city: "Atlantis" }, known: false });
  expect(findPlace("Bad  Tölz")).toEqual({ where: { city: "Bad Tölz" }, known: false });
});

test("country names", () => {
  expect([countryName("DE"), countryName("US"), countryName("ZZ"), countryName("de")]).toEqual([
    "Germany",
    "United States",
    null,
    null,
  ]);
});
