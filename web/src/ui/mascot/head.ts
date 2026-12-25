import { EYE, HAWK_ENTERS_LOW } from "../art";

/** The head of the hawk as one line that bends. Each point of the drawing hangs on what carries it: the skull on the neck,
 * the lower beak on its hinge, the crest on the skull. So the line never breaks, however the hawk turns. The numbers are
 * those of the drawing in `art.ts`, which looks to the left; whoever shows it turns it round. */

type At = [x: number, y: number];

/** What can move. At nought the hawk is the one in the drawing. */
export const REST = {
  /** Degrees. Up is more. */
  tilt: 0,
  /** The head forward and up, in the units of the drawing. */
  reach: 0,
  rise: 0,
  /** How far the beak is open and the crest stands up, in degrees. */
  beak: 0,
  crest: 0,
  /** The brow up, in units. */
  brow: 0,
  /** The lid: 0 open, 1 shut. */
  lid: 0,
  /** How much wider than usual the eye is open. */
  wide: 0,
  /** Where the pupil is, from -1 to 1 each way. Forward and up are more. */
  ahead: 0.45,
  above: 0,
  /** Down behind the line: 0 is up, 1 gone. */
  gone: 0,
};
export type Pose = typeof REST;

/** The line that the hawk comes up from. */
export const GROUND = 800;
/** In front it is the drawing with the short neck. Behind, the neck runs out into the same ground. */
const LINE = `${HAWK_ENTERS_LOW.split("C1096")[0]}C1062 732 1112 800 1236 800L3200 800`;

const RAD = Math.PI / 180;
const clamp = (at: number) => Math.min(1, Math.max(0, at));
const turned = ([x, y]: At, [cx, cy]: At, degrees: number): At => {
  const [cos, sin] = [Math.cos(degrees * RAD), Math.sin(degrees * RAD)];
  return [cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos];
};

const NECK: At = [720, 640];
const HINGE: At = [470, 585];
const CREST: At = [770, 170];

/** What carries each point, and how firmly. Worked out once. */
const POINTS = [...LINE.matchAll(/([MLC]?)\s*(-?\d+) (-?\d+)/g)].map(([, kind = "", left, top]) => {
  const [x, y] = [Number(left), Number(top)];
  const inHead = y < 700 && x > 180 && x < 1030;
  return {
    kind,
    at: [x, y] as At,
    // The chin belongs to the head whole; the neck gives more the higher up it is.
    head: x < 430 && y < 700 ? 1 : clamp((GROUND - y) / 260),
    beak: inHead && x < 460 && y > 560 && y < 660 ? clamp((470 - x) / 190) : 0,
    crest: x > 790 && y > 100 && y < 275 ? clamp((x - 770) / 150) * clamp((285 - y) / 60) : 0,
    brow: y > 250 && y < 340 && x > 420 && x < 660 ? 1 : 0,
  };
});

/** Moves something that sits in the head the way the head goes. */
export function carried(at: At, pose: Pose, firmly = 1): At {
  const [x, y] = turned(at, NECK, pose.tilt * firmly);
  return [x - pose.reach * firmly, y - pose.rise * firmly + pose.gone * 1000];
}

export function headLine(pose: Pose): string {
  const line = POINTS.map(({ kind, at, head, beak, crest, brow }) => {
    let point = at;
    if (beak) point = turned(point, HINGE, -pose.beak * beak);
    if (crest) point = turned(point, CREST, -pose.crest * crest);
    if (brow) point = [point[0], point[1] - pose.brow];
    const [x, y] = carried(point, pose, head);
    return `${kind}${x.toFixed(1)} ${Math.min(GROUND, y).toFixed(1)}`;
  }).join(" ");
  // Under the neck the drawing has no ground. Once the hawk is down behind the line, that has to be whole.
  return pose.gone > 0.3 ? `${line}M420 ${GROUND}H1240` : line;
}

/** The lid as two shapes: what it covers, and its edge. */
export function lid(shut: number): { skin: string; edge: string } {
  const { x, y } = EYE;
  // Open, it ends at the corner of the beak. Shut, it is a small bow of its own that touches nothing.
  const free = clamp(shut * 2 - 1);
  const [front, back] = [x - 66 + 48 * free, x + 88 + 20 * free];
  const low = (y - 125 + shut * 208 - 22 * free).toFixed(1);
  const edge = `M${front} ${y - 6}C${front + 22} ${low} ${back - 38} ${low} ${back} ${y - 30}`;
  return { edge, skin: `${edge}V${y - 100}H${x - 80}V${y + 60 * free}Z` };
}
