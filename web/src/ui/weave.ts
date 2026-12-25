/** Where the line goes on its way down: round an eye, or through a bead such as the box of a picked job. */
export type Stop = { x: number; y: number; round: true } | { x: number; y: number; radius?: number };

const n = (value: number) => Math.round(value * 10) / 10;

/**
 * The path of the line: straight down at `at`, over to each stop and back, and then either on to `to` or into `end`,
 * which is where the button is. All in pixels of the box it is drawn in, stops from top to bottom.
 */
export function weave({
  at,
  from = 0,
  to,
  stops = [],
  end,
  swing = 26,
  corner = 24,
}: {
  at: number;
  from?: number;
  to?: number;
  stops?: Stop[];
  end?: { x: number; y: number };
  swing?: number;
  corner?: number;
}): string {
  let path = `M${n(at)} ${n(from)}`;
  let x = at;
  let y = from;
  const over = (toX: number, toY: number) => {
    const start = Math.max(y, toY - swing);
    if (start > y) path += `L${n(x)} ${n(start)}`;
    const high = toY - start;
    path += `C${n(x)} ${n(start + high * 0.55)} ${n(toX)} ${n(toY - high * 0.55)} ${n(toX)} ${n(toY)}`;
    x = toX;
    y = toY;
  };
  stops.forEach((stop, index) => {
    if ("round" in stop) {
      if (x !== at) over(at, y + swing);
      const radius = Math.abs(stop.x - at);
      const sweep = stop.x < at ? 1 : 0;
      const arc = (toX: number) => `A${n(radius)} ${n(radius)} 0 0 ${sweep} ${n(toX)} ${n(stop.y)}`;
      path += `L${n(at)} ${n(stop.y)}${arc(2 * stop.x - at)}${arc(at)}`;
      y = stop.y;
      return;
    }
    const radius = stop.radius ?? 12;
    if (x !== stop.x) over(stop.x, stop.y - radius);
    path += `L${n(x)} ${n(stop.y + radius)}`;
    y = stop.y + radius;
    // Two beads close together stay on one string.
    const next = stops[index + 1];
    const near = next && !("round" in next) && next.x === stop.x && next.y - stop.y < 2 * (swing + radius) + 8;
    if (!near) over(at, y + swing);
  });
  if (end) {
    const bend = Math.min(corner, Math.abs(end.x - x), Math.abs(end.y - y));
    const way = Math.sign(end.x - x) || 1;
    path += `L${n(x)} ${n(end.y - bend)}Q${n(x)} ${n(end.y)} ${n(x + way * bend)} ${n(end.y)}L${n(end.x)} ${n(end.y)}`;
  } else if (to !== undefined && to > y) path += `L${n(x)} ${n(to)}`;
  return path;
}

/** Out of a line that ends at `from`, up or down in the gap between the two, and in to `end`. */
export function grown(from: { x: number; y: number }, end: { x: number; y: number }): string {
  const at = (from.x + end.x) / 2;
  const way = Math.sign(end.y - from.y) || 1;
  const bend = Math.min(end.x - at, Math.abs(end.y - from.y) / 2);
  return (
    `M${n(from.x)} ${n(from.y)}Q${n(at)} ${n(from.y)} ${n(at)} ${n(from.y + way * bend)}` +
    `L${n(at)} ${n(end.y - way * bend)}Q${n(at)} ${n(end.y)} ${n(end.x)} ${n(end.y)}`
  );
}
