import { EYE } from "../art";
import { carried, headLine, lid, type Pose, REST } from "./head";
import { type HawkNews, justSaid } from "./news";

/** What the hawk is heading for, some at a time: `[milliseconds from the start, what changes]`. */
type Clip = [at: number, to: Partial<Pose>][];
type Part = keyof Pose;

/** How fast each part follows what is asked of it, and how soon it comes to rest. Each is a spring of its own. */
const SPRING: Record<Part, [stiff: number, damp: number]> = {
  tilt: [150, 17],
  reach: [150, 18],
  rise: [170, 16],
  beak: [700, 36],
  crest: [900, 26],
  brow: [420, 30],
  lid: [1500, 72],
  wide: [420, 26],
  ahead: [620, 46],
  above: [620, 46],
  gone: [130, 17],
};
const PARTS = Object.keys(REST) as Part[];

const BLINK: Clip = [
  [0, { lid: 1 }],
  [110, { lid: 0 }],
];
const blinkAt = (at: number): Clip => BLINK.map(([when, to]) => [at + when, to]);

/** Reads two lines, one jump of the eye after the other. */
const READING: Clip = [0, 1, 2].flatMap((line) =>
  [-0.9, -0.5, -0.1, 0.3, 0.7, 1].map((ahead, at): Clip[number] => [
    line * 780 + at * 115,
    { ahead, above: -0.35 - line * 0.2, tilt: -5 - line * 2, reach: ahead * 40, brow: -10 },
  ]),
);

const NEWS: Record<Exclude<HawkNews, "sent" | "waiting">, Clip> = {
  working: [...READING, [2350, REST], ...blinkAt(2400)],
  found: [[0, { wide: 1, brow: 24, crest: 18, rise: 44, ahead: 0.75, tilt: 3 }], [900, REST], ...blinkAt(950)],
  failed: [
    [0, { lid: 0.55, tilt: -7, rise: -30 }],
    [350, { lid: 1, tilt: -8, rise: -58, crest: -10 }],
    [1250, { lid: 0.4 }],
    [1500, REST],
  ],
  done: [
    [0, { rise: 26, tilt: 5, crest: 8 }],
    [190, { rise: -46, tilt: -12 }],
    [420, { rise: 18, tilt: 4 }],
    [620, { rise: -34, tilt: -9 }],
    [840, REST],
    ...blinkAt(900),
  ],
};

/** What it does when it is pressed, one after the other. */
const PRESSED: Clip[] = [
  // Cries out.
  [
    [0, { beak: 34, crest: 28, tilt: 11, brow: 16, rise: 20, wide: 0.6 }],
    [330, { beak: 14 }],
    [430, { beak: 36 }],
    [800, REST],
  ],
  // Shakes itself, and its feathers stand up.
  [
    [0, { lid: 1, crest: 38, reach: -34, tilt: 8, rise: 12 }],
    [100, { crest: -14, reach: 34, tilt: -7 }],
    [200, { crest: 40, reach: -32, tilt: 7 }],
    [300, { crest: -12, reach: 30, tilt: -6 }],
    [400, { crest: 36, reach: -20, tilt: 4 }],
    [520, { crest: 16, reach: 0, tilt: 0 }],
    [700, REST],
  ],
  // Goes down behind the line, looks over it, and comes back.
  [
    [0, { gone: 0.75, crest: -8 }],
    [520, { gone: 0.36, ahead: -0.6, above: 0.2 }],
    [900, { ahead: 0.9 }],
    [1250, { gone: 0, crest: 14, ahead: 0.45, above: 0 }],
    [1600, REST],
  ],
  // Cocks its head, and clacks its beak twice.
  [
    [0, { tilt: 13, reach: -26, brow: 14, wide: 0.5, ahead: 0.1, above: -0.3 }],
    [420, { beak: 18 }],
    [500, { beak: 0 }],
    [590, { beak: 18 }],
    [670, { beak: 0 }],
    [1050, REST],
    ...blinkAt(1100),
  ],
];

const ASLEEP: Partial<Pose> = { lid: 1, rise: -46, tilt: -7, crest: -8, reach: 4 };
const WOKEN: Clip = [
  [0, { ...REST, wide: 1, brow: 26, crest: 26, rise: 52, beak: 9 }],
  [420, { rise: 0, beak: 0, crest: 6 }],
  [700, REST],
  ...blinkAt(650),
  ...blinkAt(930),
];
const TAKES_OFF: Clip = [[0, { rise: -120, reach: -34, tilt: 9, above: 0.8, ahead: 0.8, crest: -10, brow: -8 }]];
const COMES_BACK: Clip = [
  [0, { ...REST, gone: 0.36, ahead: 0.95, above: 0.5 }],
  [420, { ahead: -0.5, above: 0 }],
  [760, { ...REST, crest: 16 }],
  [1050, REST],
  ...blinkAt(1080),
];

const NAP_AFTER = 60_000;
const CROUCH = 190;
const isCalm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const pick = (from: number, to: number) => from + Math.random() * (to - from);

/** Makes the drawing move for as long as it can be seen, and gives back how to stop it. Nothing here goes through React:
 * a frame writes a few attributes, and there are frames only while something is on its way. */
export function live(svg: SVGSVGElement): () => void {
  const part = (name: string) => svg.querySelector(`[data-hawk="${name}"]`) as SVGElement;
  const [line, eye, ball, pupil, skin, edge] = ["line", "eye", "ball", "pupil", "skin", "edge"].map(part) as [
    SVGElement,
    SVGElement,
    SVGElement,
    SVGElement,
    SVGElement,
    SVGElement,
  ];

  const now: Pose = { ...REST };
  const speed = Object.fromEntries(PARTS.map((name) => [name, 0])) as Pose;
  let goal: Pose = { ...REST };
  let clip: Clip = [];
  let started = 0;
  let frame = 0;
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seen = false;
  let asleep = false;
  let away = false;
  let presses = 0;
  let active = performance.now();
  /** What it looks at of its own will, on the screen. A clip that moves the eye goes first. */
  let watching: { x: number; y: number } | null = null;
  const stop = new AbortController();

  const draw = () => {
    line.setAttribute("d", headLine(now));
    const [x, y] = carried([EYE.x, EYE.y], now);
    eye.setAttribute("transform", `translate(${x - EYE.x} ${y - EYE.y}) rotate(${now.tilt} ${EYE.x} ${EYE.y})`);
    ball.setAttribute("r", String(EYE.ball * (1 + 0.16 * now.wide)));
    ball.setAttribute("visibility", now.lid > 0.95 ? "hidden" : "visible");
    pupil.setAttribute("visibility", now.lid > 0.95 ? "hidden" : "visible");
    pupil.setAttribute("r", String(EYE.pupil * (1 - 0.14 * now.wide)));
    pupil.setAttribute("cx", String(EYE.x - now.ahead * 31));
    pupil.setAttribute("cy", String(EYE.y - now.above * 27));
    const shown = now.lid > 0.03 ? lid(now.lid) : { skin: "", edge: "" };
    skin.setAttribute("d", shown.skin);
    edge.setAttribute("d", shown.edge);
  };

  /** Where the pupil has to go, and a little of the head with it, to look at something on the screen. */
  const towards = ({ x, y }: { x: number; y: number }): Partial<Pose> => {
    const box = svg.getBoundingClientRect();
    // The eye is where it is in the drawing, turned round.
    const ahead = x - (box.left + box.width * 0.533);
    const above = box.top + box.height * 0.5 - y;
    const far = Math.hypot(ahead, above) || 1;
    const much = Math.min(1, far / 120);
    return {
      ahead: (ahead / far) * much,
      above: (above / far) * much,
      tilt: Math.max(-5, Math.min(6, (above / far) * much * 8)),
      reach: Math.max(-14, Math.min(14, (ahead / far) * much * 14)),
    };
  };

  const step = (at: number) => {
    const passed = Math.min(0.05, Math.max(0.001, (at - last) / 1000));
    last = at;
    while (clip[0] && at - started >= clip[0][0]) {
      goal = { ...goal, ...clip[0][1] };
      clip = clip.slice(1);
      if (clip.length === 0 && watching && !asleep && !away) goal = { ...goal, ...towards(watching) };
    }
    let moving = clip.length > 0;
    // In small steps, or a stiff spring would run away on a slow screen.
    const steps = Math.ceil(passed / 0.006);
    for (let one = 0; one < steps; one++) {
      for (const name of PARTS) {
        const [stiff, damp] = SPRING[name];
        speed[name] += ((goal[name] - now[name]) * stiff - speed[name] * damp) * (passed / steps);
        now[name] += speed[name] * (passed / steps);
      }
    }
    for (const name of PARTS) {
      const size = name === "reach" || name === "rise" || name === "brow" ? 0.4 : name === "tilt" ? 0.05 : 0.004;
      if (Math.abs(goal[name] - now[name]) > size || Math.abs(speed[name]) > size * 8) moving = true;
      else [now[name], speed[name]] = [goal[name], 0];
    }
    draw();
    frame = moving ? requestAnimationFrame(step) : 0;
  };
  const go = () => {
    if (frame || !seen || document.hidden || isCalm()) return;
    last = performance.now();
    frame = requestAnimationFrame(step);
  };
  const halt = () => {
    cancelAnimationFrame(frame);
    frame = 0;
  };
  const play = (next: Clip) => {
    clip = [...next].sort(([a], [b]) => a - b);
    started = performance.now();
    go();
  };
  const watch = (where: { x: number; y: number } | null) => {
    watching = where;
    if (clip.length > 0 || asleep || away) return;
    goal = { ...goal, ...(where ? towards(where) : { ahead: REST.ahead, above: 0, tilt: 0, reach: 0 }) };
    go();
  };

  /** The next small thing it does of its own accord. There is one timer, and none while nobody can see it. */
  const plan = () => {
    clearTimeout(timer);
    if (!seen || asleep || away || document.hidden || isCalm()) return;
    timer = setTimeout(idle, pick(1900, 6200));
  };
  const idle = () => {
    if (performance.now() - active > NAP_AFTER) {
      asleep = true;
      svg.dataset.asleep = "";
      play([
        [0, { lid: 0.6, rise: -14 }],
        [500, { lid: 0.25 }],
        [900, { lid: 0.7, tilt: -4, rise: -26 }],
        [1700, { ...REST, ...ASLEEP }],
      ]);
      return;
    }
    if (clip.length === 0) {
      const chance = Math.random();
      // The list is a little ahead and below.
      if (chance < 0.16) play([[0, { ahead: 1, above: -0.5, tilt: -5, reach: 12 }], [900, REST], ...blinkAt(940)]);
      else if (chance < 0.3) play([[0, { tilt: 9, reach: -18, brow: 8 }], ...blinkAt(500), [1100, REST]]);
      else play(chance < 0.42 ? [...BLINK, ...blinkAt(230)] : BLINK);
    }
    plan();
  };
  const wake = () => {
    active = performance.now();
    if (!asleep) return;
    asleep = false;
    delete svg.dataset.asleep;
    play(WOKEN);
    plan();
  };

  /** Where the forms are that wait, on this screen. */
  const applications = () => {
    for (const link of document.querySelectorAll('nav a[href="/applications"]')) {
      const box = link.getBoundingClientRect();
      if (box.width > 0) return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }
    return { x: 0, y: window.innerHeight };
  };
  const waiting = (): Clip => {
    const there = { ...towards(applications()), tilt: -9, brow: 10 };
    const here = { ahead: -0.05, above: 0, tilt: 6, reach: -12, wide: 0.4, brow: 16 };
    return [[0, there], [650, here], ...blinkAt(950), [1250, there], [1800, here], [2400, REST], ...blinkAt(2450)];
  };

  const fly = async () => {
    away = true;
    clearTimeout(timer);
    play(TAKES_OFF);
    try {
      const [{ flight }] = await Promise.all([import("./flight"), new Promise((done) => setTimeout(done, CROUCH))]);
      const flown = flight((line as SVGPathElement).getScreenCTM() ?? new DOMMatrix(), stop.signal);
      // It is in the air. What is left of it here is the line, lying flat.
      Object.assign(now, REST, { gone: 1 });
      Object.assign(speed, Object.fromEntries(PARTS.map((name) => [name, 0])));
      goal = { ...now };
      clip = [];
      draw();
      await flown;
      await new Promise((done) => setTimeout(done, 380));
    } catch {
      // The drawing did not get here. Then it stays at home.
    }
    away = false;
    if (stop.signal.aborted) return;
    play(COMES_BACK);
    plan();
  };

  /** Without motion the eye may still change, and nothing else. */
  const quietly = (news: HawkNews) => {
    clearTimeout(timer);
    Object.assign(now, REST, news === "failed" ? { lid: 0.6 } : { wide: 1, ahead: news === "found" ? 0.9 : 0 });
    draw();
    timer = setTimeout(() => {
      Object.assign(now, REST);
      draw();
    }, 1600);
  };
  const hear = (news: HawkNews) => {
    if (!seen || away || document.hidden) return;
    if (isCalm()) return quietly(news);
    asleep = false;
    delete svg.dataset.asleep;
    active = performance.now();
    if (news === "sent") fly();
    else {
      play([[0, REST], ...(news === "waiting" ? waiting() : NEWS[news])]);
      plan();
    }
  };

  const { signal } = stop;
  const quiet = { passive: true, signal } as const;
  const isFine = matchMedia("(pointer: fine)");
  const told = (event: Event) => {
    if (!seen) return;
    justSaid();
    hear((event as CustomEvent<HawkNews>).detail);
  };
  window.addEventListener("hawk", told, { signal });
  window.addEventListener(
    "pointermove",
    (event) => {
      if (!seen) return;
      wake();
      if (isFine.matches && event.pointerType !== "touch") watch({ x: event.clientX, y: event.clientY });
    },
    quiet,
  );
  window.addEventListener("pointerdown", () => seen && wake(), quiet);
  window.addEventListener("keydown", () => seen && wake(), quiet);
  const field = (event: Event) => {
    const box = event.target;
    if (!seen || !(box instanceof HTMLInputElement || box instanceof HTMLTextAreaElement)) return;
    const { left, top, width, height } = box.getBoundingClientRect();
    // About where the letters are.
    watch({ x: left + Math.min(width, 12 + (box.value.length % 80) * 8), y: top + Math.min(height, 40) / 2 });
  };
  window.addEventListener("focusin", field, quiet);
  window.addEventListener("input", field, quiet);
  document.addEventListener(
    "visibilitychange",
    () => {
      active = performance.now();
      // What it was in the middle of ends once somebody can see it.
      if (document.hidden) halt();
      else {
        wake();
        go();
      }
      plan();
    },
    { signal },
  );
  svg.addEventListener(
    "click",
    () => {
      if (away || isCalm()) return;
      play([[0, REST], ...(PRESSED[presses % PRESSED.length] ?? [])]);
      presses += 1;
      plan();
    },
    { signal },
  );

  // There is one hawk in the sidebar and one on top of a phone, and only the one that shows is awake.
  const looker = new IntersectionObserver(([entry]) => {
    seen = entry?.isIntersecting ?? false;
    svg.toggleAttribute("data-unseen", !seen);
    if (seen) {
      active = performance.now();
      plan();
      const news = justSaid();
      if (news) hear(news);
    } else {
      clearTimeout(timer);
      halt();
    }
  });
  looker.observe(svg);

  return () => {
    stop.abort();
    looker.disconnect();
    clearTimeout(timer);
    halt();
  };
}
