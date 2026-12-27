import { expect, test } from "bun:test";
import { separate } from "./chips";

test("a place keeps its comma, and a title ends at one", () => {
  expect(separate("Austin, TX", { commas: false })).toEqual(["Austin, TX"]);
  expect(separate("Austin, TX; Berlin, Germany;", { commas: false })).toEqual(["Austin, TX", "Berlin, Germany"]);
  expect(separate("Backend Engineer, Data Analyst,", { commas: true })).toEqual(["Backend Engineer", "Data Analyst"]);
});

test("several lines are several of them", () => {
  expect(separate("Austin, TX\r\nParis, Texas\n\n", { commas: false })).toEqual(["Austin, TX", "Paris, Texas"]);
  expect(separate("Baker\nCook, Waiter", { commas: true })).toEqual(["Baker", "Cook", "Waiter"]);
});

test("a company keeps its comma, and what is too long is cut", () => {
  expect(separate("Example, Inc.", { commas: false })).toEqual(["Example, Inc."]);
  expect(separate("Northwind Traders", { commas: false, longest: 9 })).toEqual(["Northwind"]);
});
