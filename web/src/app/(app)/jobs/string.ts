// The geometry of the line where the list ends and the bar begins. Apart from its looks, with tests.
import { weave } from "@/ui/weave";

/** How far from the left edge the line runs, so that all of its width shows. */
export const EDGE = 1.5;
/** The height the line takes in the bar to come upright. */
const SETTLE = 12;

/** Where the line of `weave` is at a height, and how far it leans to the right there for each pixel down. */
export function crossing(path: string, y: number): { x: number; lean: number } {
  let from = { x: EDGE, y: 0 };
  for (const [, step, numbers = ""] of path.matchAll(/([MLC])([^MLC]*)/g)) {
    const at = numbers.trim().split(/\s+/).map(Number);
    const to = { x: at.at(-2) ?? 0, y: at.at(-1) ?? 0 };
    if (step !== "M" && from.y <= y && y <= to.y && to.y > from.y) {
      if (step === "L") return { x: to.x, lean: 0 };
      const [x1 = 0, y1 = 0, x2 = 0, y2 = 0] = at;
      const on = (a: number, b: number, c: number, d: number, t: number) =>
        (1 - t) ** 3 * a + 3 * (1 - t) ** 2 * t * b + 3 * (1 - t) * t * t * c + t ** 3 * d;
      const point = (t: number) => ({ x: on(from.x, x1, x2, to.x, t), y: on(from.y, y1, y2, to.y, t) });
      let low = 0;
      let high = 1;
      for (let i = 0; i < 20; i++) {
        const middle = (low + high) / 2;
        if (point(middle).y < y) low = middle;
        else high = middle;
      }
      const here = point(low);
      const before = point(Math.max(0, low - 0.02));
      const after = point(Math.min(1, low + 0.02));
      return { x: here.x, lean: (after.x - before.x) / (after.y - before.y || 1) };
    }
    from = to;
  }
  return { x: EDGE, lean: 0 };
}

/** Takes the line over at the top of the bar, however it leans there, and leads it into the button. */
export function intoButton({ x, lean }: { x: number; lean: number }, end: { x: number; y: number }): string {
  const upright = Math.min(end.x - 10, Math.max(EDGE, x + (lean * SETTLE) / 2));
  const start = `M${x.toFixed(1)} 0Q${upright.toFixed(1)} ${SETTLE / 2} ${upright.toFixed(1)} ${SETTLE}`;
  return start + weave({ at: upright, from: SETTLE, end });
}
