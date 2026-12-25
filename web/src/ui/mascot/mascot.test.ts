import { expect, test } from "bun:test";
import { HAWK_HEAD } from "../art";
import { beat, paper, tail, wing } from "./bird";
import { GROUND, headLine, REST } from "./head";
import { justSaid, tellHawk } from "./news";

const numbers = (line: string) => [...line.matchAll(/-?\d+(?:\.\d+)?/g)].map(([one]) => Number(one));
const heights = (line: string) => numbers(line).filter((_, at) => at % 2 === 1);

test("at rest it is the head of the drawing, point for point", () => {
  const skull = numbers(HAWK_HEAD.slice(HAWK_HEAD.indexOf("C206 628"), HAWK_HEAD.indexOf("C1076")));
  expect(numbers(headLine(REST)).join(" ")).toContain(skull.join(" "));
});

test("the line never goes below its ground, and lies flat on it while the hawk is out", () => {
  for (const pose of [{ tilt: -14, rise: -120 }, { gone: 0.4 }, { beak: 40, tilt: -10 }]) {
    expect(Math.max(...heights(headLine({ ...REST, ...pose })))).toBe(GROUND);
  }
  expect(new Set(heights(headLine({ ...REST, gone: 1 })))).toEqual(new Set([GROUND]));
});

test("the wings beat from high above the back to below the belly, and every line of them can be drawn", () => {
  const tops = Array.from({ length: 40 }, (_, at) => {
    const pose = beat(at / 40);
    const lines = [wing(pose, true), wing(pose, false), tail(pose.fan)].flatMap(({ edge, quills }) => [edge, quills]);
    for (const line of [...lines, ...Object.values(paper(at))]) expect(line).not.toMatch(/NaN|Infinity|e-/);
    return heights(wing(pose, true).edge);
  });
  expect(Math.min(...tops.flat())).toBeLessThan(-1200);
  expect(Math.max(...tops.flat())).toBeGreaterThan(1500);
});

test("on their way down the wings are never seen from their edge", () => {
  for (let at = 0; at < 0.52; at += 0.002) {
    const pose = beat(at);
    expect(Math.min(wing(pose, true).open, wing(pose, false).open)).toBeGreaterThan(0.2);
  }
});

test("news from before the hawk was there is told once", () => {
  Object.assign(globalThis, { window: new EventTarget() });
  tellHawk("found");
  Reflect.deleteProperty(globalThis, "window");
  expect(justSaid()).toBe("found");
  expect(justSaid()).toBeNull();
});
