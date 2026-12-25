import { HAWK_HEAD } from "../art";

/** The whole hawk on the wing, as lines. Everything is in the units of the head in `art.ts`, so it looks to the left like
 * that one, and whoever draws it turns it round. The body is flat. A wing is a real one: it bends at the shoulder, the
 * elbow and the wrist, its feathers fan out from the bones, and it is seen from a little below and in front. */

type At = [x: number, y: number];

export interface Wings {
  /** How far the arm is up, and the hand behind the wrist, in degrees. */
  arm: number;
  hand: number;
  /** 0 is a wing spread out, 1 one drawn in at the wrist. */
  fold: number;
  /** The front edge of the wing down and its feathers up, as when it pushes. */
  twist: number;
  /** The tail: 0 shut, 1 a full fan. */
  fan: number;
}

const RAD = Math.PI / 180;
/** From which side the wings are seen. */
const TURNED = 23 * RAD;
const BELOW = 5 * RAD;
export const SHOULDER: At = [1080, 720];

const mix = (from: number, to: number, at: number) => from + (to - from) * at;
const put = ([x, y]: At) => `${Math.round(x)} ${Math.round(y)}`;

/** A line as points, with a letter in front of each new kind of step, so that it can be bent before it is written. */
type Step = ["M" | "L" | "C", ...At[]];
const write = (steps: Step[], bend: (at: At) => At) =>
  steps.map(([kind, ...points]) => kind + points.map((at) => put(bend(at))).join(" ")).join("");

/** The feathers from the tip of the wing to the body: where on its bone one sits, which way it points with the wing
 * spread and drawn in, how long and wide it is, and how deep the gap behind it goes. */
type Feather = [bone: 0 | 1 | 2, along: number, open: number, shut: number, long: number, wide: number, gap: number];
const FEATHERS: Feather[] = [
  [2, 1.0, 3, 54, 1060, 72, 0.5],
  [2, 0.88, 18, 62, 1170, 76, 0.47],
  [2, 0.72, 33, 69, 1190, 80, 0.48],
  [2, 0.52, 47, 76, 1140, 88, 0.54],
  [2, 0.32, 60, 82, 1050, 100, 0.68],
  [2, 0.08, 73, 88, 960, 116, 0.84],
  [1, 0.76, 83, 93, 890, 120, 0.87],
  [1, 0.4, 89, 97, 860, 120, 0.87],
  [1, 0.04, 94, 100, 840, 120, 0.87],
  [0, 0.5, 99, 103, 800, 116, 0.87],
];

/** One wing laid flat: `x` goes out from the body, `y` goes back. */
function flatWing(fold: number): { edge: Step[]; quills: [At, At][] } {
  const bone = (from: At, long: number, open: number, shut: number): At => {
    const way = mix(open, shut, fold) * RAD;
    return [from[0] + Math.cos(way) * long, from[1] + Math.sin(way) * long];
  };
  const shoulder: At = [0, 0];
  const elbow = bone(shoulder, 500, 24, 58);
  const wrist = bone(elbow, 640, -30, -50);
  const hand = bone(wrist, 400, 12, 50);
  const bones = [
    [shoulder, elbow],
    [elbow, wrist],
    [wrist, hand],
  ] as const;

  const edge: Step[] = [["M", [-60, 20]]];
  const quills: [At, At][] = [];
  // The skin between the shoulder and the wrist is one tight curve, whatever the elbow does behind it.
  edge.push(["C", [wrist[0] * 0.35, -70], [wrist[0] * 0.7, wrist[1] - 90], [wrist[0] + 40, wrist[1] - 70]]);
  FEATHERS.forEach(([on, along, open, shut, long, wide, gap], at) => {
    const [from, to] = bones[on];
    const root: At = [mix(from[0], to[0], along), mix(from[1], to[1], along)];
    const way = mix(open, shut, fold) * RAD;
    const out: At = [Math.cos(way), Math.sin(way)];
    const side: At = [out[1], -out[0]];
    const reach = (far: number, off: number): At => [
      root[0] + out[0] * far + side[0] * off,
      root[1] + out[1] * far + side[1] * off,
    ];
    if (at === 0)
      edge.push(["C", reach(long * 0.2, wide * 1.2), reach(long * 0.5, wide * 1.25), reach(long - wide, wide)]);
    else edge.push(["L", reach(long - wide, wide)]);
    edge.push(["C", reach(long + wide * 0.36, wide), reach(long + wide * 0.36, -wide), reach(long - wide, -wide)]);
    const notch = reach(long * gap, -wide);
    edge.push(["L", notch]);
    quills.push([notch, reach(long * gap * 0.58, -wide * 0.9)]);
  });
  edge.push(["L", [-60, 640]]);
  return { edge, quills };
}

/** Bends the flat wing at the shoulder and, softly, at the wrist, and looks at it from where the person is. */
function seen({ arm, hand, twist }: Wings, near: boolean) {
  const a = arm * RAD;
  const h = hand * RAD;
  const [soft, done] = [520, 1350];
  const turn = (h - a) / (done - soft) || 1e-9;
  return ([out, back]: At): At => {
    const far = Math.min(Math.max(out, soft), done);
    const angle = a + turn * (far - soft);
    const first = Math.min(out, soft);
    let side = Math.cos(a) * first + (Math.sin(angle) - Math.sin(a)) / turn + Math.max(0, out - done) * Math.cos(h);
    let up = Math.sin(a) * first + (Math.cos(a) - Math.cos(angle)) / turn + Math.max(0, out - done) * Math.sin(h);
    // At the body it cannot twist, and at the tip it does so the most.
    const twisted = twist * RAD * Math.min(1, Math.max(0, out / 800));
    const lift = back * Math.sin(twisted);
    side -= Math.sin(angle) * lift;
    up += Math.cos(angle) * lift;
    const toUs = near ? side : -side;
    const along = back * Math.cos(twisted);
    const x = along * Math.cos(TURNED) + toUs * Math.sin(TURNED);
    const z = toUs * Math.cos(TURNED) - along * Math.sin(TURNED);
    // Where it grows out of the back it lies along the back, which slopes.
    const slope = back * 0.4 * Math.max(0, 1 - Math.max(0, out) / 1100);
    return [SHOULDER[0] + x, SHOULDER[1] - up * Math.cos(BELOW) - z * Math.sin(BELOW) + slope];
  };
}

/** `open` is how much of the hand shows, from 0, when it is seen from its edge, to about 1. */
export function wing(pose: Wings, near: boolean): { edge: string; quills: string; open: number } {
  const { edge, quills } = flatWing(pose.fold);
  const bend = seen(pose, near);
  const [wrist, tip, behind] = [bend([1200, 0]), bend([1800, 0]), bend([1200, 600])];
  const open =
    Math.abs((tip[0] - wrist[0]) * (behind[1] - wrist[1]) - (tip[1] - wrist[1]) * (behind[0] - wrist[0])) / 360_000;
  // Seen from its edge a wing has no room for the lines between its feathers, and they would run into one blot.
  let before = bend([2000, 0]);
  const lines = quills.slice(0, -1).flatMap(([from, to]): Step[] => {
    const [start, end] = [bend(from), bend(to)];
    const long = Math.hypot(end[0] - start[0], end[1] - start[1]) || 1;
    const room =
      Math.abs((start[0] - before[0]) * (end[1] - start[1]) - (start[1] - before[1]) * (end[0] - start[0])) / long;
    before = start;
    const shown = Math.min(1, Math.max(0, (room - 70) / 60));
    if (shown === 0) return [];
    return [
      ["M", start],
      ["L", [mix(start[0], end[0], shown), mix(start[1], end[1], shown)]],
    ];
  });
  return { edge: write(edge, bend), quills: write(lines, (at) => at), open };
}

/** The tail, on its own because it opens and shuts. It lies behind the body. */
export function tail(fan: number): { edge: string; quills: string } {
  const root: At = [1760, 1150];
  const count = 5;
  const edge: Step[] = [["M", [root[0] - 200, root[1] - 130]]];
  const quills: Step[] = [];
  for (let at = 0; at < count; at++) {
    const way = (16 + mix(6, 17, fan) * (at - (count - 1) / 2)) * RAD;
    const out: At = [Math.cos(way), Math.sin(way)];
    const wide = mix(52, 88, fan);
    const long = 860 - Math.abs(at - 2) * 26;
    const on = (far: number, off: number): At => [
      root[0] + out[0] * far + out[1] * off,
      root[1] + out[1] * far - out[0] * off,
    ];
    edge.push(["L", on(long - wide, wide)]);
    edge.push(["C", on(long + wide * 0.36, wide), on(long + wide * 0.36, -wide), on(long - wide, -wide)]);
    const gap = on(long * 0.86, -wide);
    edge.push(["L", gap]);
    if (at < count - 1) quills.push(["M", gap], ["L", on(long * 0.42, -wide * 0.5)]);
  }
  edge.push(["L", [root[0] - 200, root[1] + 150]]);
  const as = (at: At) => at;
  return { edge: write(edge, as), quills: write(quills, as) };
}

/** Where the claws hold the sheet. */
const GRIP: At = [1300, 1690];

/** The sheet of paper: it hangs from the claws and the wind takes its lower end. `swing` is how far, in degrees. */
export function paper(swing: number): { sheet: string; words: string } {
  const [wide, long] = [760, 1000];
  // Down along the sheet the wind has more and more of it.
  const bend = ([x, y]: At): At => {
    const way = (swing * 0.35 + (swing * y) / long / 1.6) * RAD;
    return [
      GRIP[0] + x * Math.cos(swing * 0.35 * RAD) + y * Math.sin(way),
      GRIP[1] - 40 + y * Math.cos(way) - x * Math.sin(swing * 0.35 * RAD),
    ];
  };
  const [left, right] = [-wide / 2, wide / 2];
  const third = long / 3;
  const sheet: Step[] = [
    ["M", [left, 0]],
    ["L", [right, 0]],
    ["C", [right, third], [right, third * 2], [right, long]],
    ["L", [left, long]],
    ["C", [left, third * 2], [left, third], [left, 0]],
  ];
  // The bird is drawn looking left and seen turned round, so the lines begin at the right.
  const words = [
    [230, 300],
    [420, 560],
    [570, 520],
    [720, 340],
  ].flatMap(([y = 0, reach = 0]): Step[] => [
    ["M", [right - 110, y]],
    ["L", [right - 110 - reach, y]],
  ]);
  return { sheet: `${write(sheet, bend)}Z`, words: write(words, bend) };
}

/** A leg in its feathers down to the ankle, and the toes that hold the sheet. */
export const LEG = "M1130 1290C1130 1420 1170 1520 1240 1580L1330 1580C1400 1520 1470 1420 1480 1300";
export const TOES =
  "M1285 1580L1285 1640C1180 1640 1140 1700 1156 1800M1285 1640C1262 1700 1262 1760 1276 1830M1285 1640C1390 1630 1424 1700 1404 1800";

/** The part of the face that the line below goes round, and the mouth, which it would both leave open. */
export const FACE =
  "M660 580C712 534 758 462 760 380C762 306 716 256 640 262C540 270 430 336 352 354C356 390 382 390 418 412C454 436 450 474 396 490C330 508 270 500 220 512L222 588C262 572 360 564 396 565C420 566 446 574 470 580C548 598 616 616 660 580Z";

const wave = (at: number) => 0.5 - 0.5 * Math.cos(Math.PI * Math.min(1, Math.max(0, at)));
/** Halfway down, the wings come by the line that we look along, and there they would be two sticks. They are past it from
 * one frame to the next: this part of the beat is left out, and the rest of the way down takes its time. */
const EDGE_ON = [0.33, 0.43] as const;
const DOWN = 0.52;
function past(now: number) {
  const [from, to] = EDGE_ON;
  const share = from / (from + DOWN - to);
  const at = now / DOWN;
  return at < share ? mix(0, from, at / share) : mix(to, DOWN, (at - share) / (1 - share));
}
/** One beat of the wings, `at` from 0 to 1: down spread out, up drawn in, the hand always a little behind the arm. */
export function beat(at: number, power = 1): Wings {
  const height = (when: number) => {
    const now = ((when % 1) + 1) % 1;
    return now < DOWN ? 1 - wave(now / DOWN) : wave((now - DOWN) / (1 - DOWN));
  };
  const time = ((at % 1) + 1) % 1;
  const now = time < DOWN ? past(time) : time;
  const push = now < DOWN ? Math.sin((now / DOWN) * Math.PI) : 0;
  const lift = now < DOWN ? 0 : Math.sin(((now - DOWN) / (1 - DOWN)) * Math.PI);
  return {
    arm: mix(10, mix(-46, 64, height(now)), power),
    hand: mix(8, mix(-58, 78, height(now - 0.1)), power),
    fold: 0.04 + 0.7 * lift * power,
    twist: (22 * push - 30 * lift) * power,
    fan: 0.35 + 0.5 * push * power,
  };
}

/** The head of the drawing, from the throat round to the nape. */
const HEAD = HAWK_HEAD.slice(HAWK_HEAD.indexOf("C444 694"), HAWK_HEAD.indexOf("C936 500"));
/** From the tail along the belly and the breast, round the head, and down the back: one line. */
export const BODY = `M1850 1262C1700 1330 1560 1372 1380 1372C1130 1372 880 1290 720 1140C590 1016 470 900 452 766${HEAD.replace("C938 308 930 356 932 412", "C950 314 960 380 990 440")}C1050 560 1180 640 1330 730C1520 840 1700 930 1880 1060`;
