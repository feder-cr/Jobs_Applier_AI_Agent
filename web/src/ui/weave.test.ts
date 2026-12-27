import { expect, test } from "bun:test";
import { grown, weave } from "./weave";

test("without stops the line runs straight down its edge", () => {
  expect(weave({ at: 2, from: 0, to: 300 })).toBe("M2 0L2 300");
});

test("it swings through a bead and back to its edge", () => {
  const path = weave({ at: 2, to: 300, stops: [{ x: 22, y: 100, radius: 12 }] });
  expect(path).toStartWith("M2 0L2 62C");
  expect(path).toContain("22 88L22 112C");
  expect(path).toEndWith("2 138L2 300");
});

test("beads close together stay on one string", () => {
  const path = weave({
    at: 2,
    stops: [
      { x: 22, y: 100 },
      { x: 22, y: 170 },
    ],
  });
  expect(path).toContain("L22 112L22 182");
});

test("it goes round an eye once and comes back to where it left", () => {
  const path = weave({ at: 0, stops: [{ x: -30, y: 50, round: true }], to: 90 });
  expect(path).toBe("M0 0L0 50A30 30 0 0 1 -60 50A30 30 0 0 1 0 50L0 90");
});

test("it ends in the button, also when there is little room for the bend", () => {
  expect(weave({ at: 2, end: { x: 52, y: 40 } })).toBe("M2 0L2 16Q2 40 26 40L52 40");
  expect(weave({ at: 2, end: { x: 12, y: 40 } })).toBe("M2 0L2 30Q2 40 12 40L12 40");
});

test("it grows out of the hawk's line, and goes down or up to what waits", () => {
  expect(grown({ x: -20, y: 70 }, { x: 0, y: 300 })).toBe("M-20 70Q-10 70 -10 80L-10 290Q-10 300 0 300");
  expect(grown({ x: -20, y: 70 }, { x: 0, y: 30 })).toBe("M-20 70Q-10 70 -10 60L-10 40Q-10 30 0 30");
  expect(grown({ x: -20, y: 70 }, { x: 0, y: 80 })).toBe("M-20 70Q-10 70 -10 75L-10 75Q-10 80 0 80");
});
