import { expect, test } from "bun:test";
import { weave } from "@/ui/weave";
import { crossing, EDGE, intoButton } from "./string";

const path = weave({ at: EDGE, to: 400, stops: [{ x: 32, y: 100, radius: 13 }] });

test("between picked jobs the line crosses at the edge", () => {
  expect(crossing(path, 20)).toEqual({ x: EDGE, lean: 0 });
  expect(crossing(path, 300)).toEqual({ x: EDGE, lean: 0 });
});

test("at a picked job it crosses at its box", () => {
  expect(crossing(path, 100)).toEqual({ x: 32, lean: 0 });
});

test("on its way to a box and back it crosses in between, leaning that way", () => {
  const there = crossing(path, 74);
  expect(there.x).toBeCloseTo(17, 0);
  expect(there.lean).toBeGreaterThan(1);
  const back = crossing(path, 126);
  expect(back.x).toBeCloseTo(17, 0);
  expect(back.lean).toBeLessThan(-1);
});

test("past its end, and without one, it is at the edge", () => {
  expect(crossing(path, 900)).toEqual({ x: EDGE, lean: 0 });
  expect(crossing("", 10)).toEqual({ x: EDGE, lean: 0 });
});

test("the bar takes it over where it is and ends in the button", () => {
  const into = intoButton({ x: 2, lean: 0 }, { x: 64, y: 36 });
  expect(into).toStartWith("M2.0 0Q2.0 6 2.0 12M2 12");
  expect(into).toEndWith("L64 36");
  expect(intoButton({ x: 17, lean: -2 }, { x: 64, y: 36 })).toStartWith("M17.0 0Q5.0 6 5.0 12");
});
