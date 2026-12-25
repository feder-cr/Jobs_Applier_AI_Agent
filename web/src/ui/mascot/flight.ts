import { EYE } from "../art";
import { BODY, beat, FACE, LEG, paper, SHOULDER, TOES, tail, wing } from "./bird";

const LASTS = 2050;
const BEATS = 5;
const RAD = Math.PI / 180;
const mix = (from: number, to: number, at: number) => from + (to - from) * at;
const clamp = (at: number, low = 0, high = 1) => Math.min(high, Math.max(low, at));

const LINE = 17;
const fine = (open: number) => (LINE * clamp(0.4 + open * 1.6, 0.4)).toFixed(1);

/** From behind to the front. The far wing and the far leg are a shade darker, and every line is as thick as any other. */
const BIRD = `
<g fill="none" stroke-width="${LINE}" stroke-linecap="round" stroke-linejoin="round" class="stroke-thread">
  <path data-fly="farEdge" class="hawk-far"/><path data-fly="farQuills"/>
  <g transform="translate(250 -40)"><path class="hawk-far" d="${LEG}"/><path d="${TOES}"/></g>
  <path data-fly="sheet" class="hawk-paper"/><path data-fly="words" class="hawk-words"/>
  <path class="fill-ground" d="${LEG}"/><path d="${TOES}"/>
  <path data-fly="tailEdge" class="hawk-tail"/><path data-fly="tailQuills"/>
  <path class="fill-ground stroke-none" d="${FACE}"/>
  <g class="stroke-none"><circle class="fill-eye" cx="${EYE.x}" cy="${EYE.y}" r="${EYE.ball}"/><circle class="fill-pupil" cx="${EYE.x - 14}" cy="${EYE.y}" r="${EYE.pupil}"/></g>
  <path data-fly="body" class="fill-ground" d="${BODY}"/>
  <path data-fly="nearEdge" class="hawk-wing"/><path data-fly="nearQuills"/>
</g>`;

/** Lets the whole hawk go from where its head is on the screen, down through the page and out at the upper right, with a
 * sheet of paper in its claws. `head` tells where the units of the drawing lie on the screen. Done when it is out. */
export function flight(head: DOMMatrix, signal: AbortSignal): Promise<void> {
  // As a popover it is over an open dialog too, where someone sends what they will not read first.
  const air = document.createElement("div");
  air.popover = "manual";
  air.className =
    "room pointer-events-none fixed inset-0 z-40 h-full max-h-none w-full max-w-none overflow-hidden bg-transparent";
  air.setAttribute("aria-hidden", "true");
  air.innerHTML = `<svg class="h-full w-full">${BIRD}</svg>`;
  document.body.append(air);
  air.showPopover?.();
  const svg = air.firstElementChild as SVGSVGElement;
  const bird = svg.firstElementChild as SVGGElement;
  const part = (name: string) => svg.querySelector(`[data-fly="${name}"]`) as SVGPathElement;
  const [farEdge, farQuills, nearEdge, nearQuills] = ["farEdge", "farQuills", "nearEdge", "nearQuills"].map(part);
  const [sheet, words, tailEdge, tailQuills] = ["sheet", "words", "tailEdge", "tailQuills"].map(part);

  const { innerWidth: wide, innerHeight: high } = window;
  const from = new DOMPoint(...SHOULDER).matrixTransform(head);
  const near = Math.abs(head.a);
  const size = clamp(wide / 12_200, 0.06, 0.12);
  // Down from its place, through the middle of the page, and up and away. What there is to press next is near the top of a
  // phone, so there it turns before it.
  const isPhone = wide < 1024;
  const xs = [from.x, from.x + wide * 0.28, wide * 0.62, wide + 1900 * size];
  const ys = [from.y, from.y + (isPhone ? 170 : high * 0.4), isPhone ? 320 : high * 0.66, -2000 * size];
  const on = (points: number[], at: number) => {
    const [a = 0, b = 0, c = 0, d = 0] = points;
    const back = 1 - at;
    return back ** 3 * a + 3 * back * back * at * b + 3 * back * at * at * c + at ** 3 * d;
  };

  return new Promise((done) => {
    const started = performance.now();
    const draw = (time: number) => {
      const passed = clamp((time - started) / LASTS);
      if (passed === 1 || signal.aborted) {
        air.remove();
        return done();
      }
      // It has to get going first.
      const at = passed ** 1.2;
      const beats = passed * BEATS - 0.08;
      const loose = clamp(passed / 0.16);
      const climb = Math.atan2(on(ys, at) - on(ys, at + 0.02), on(xs, at + 0.02) - on(xs, at)) / RAD;
      const pitch = clamp(climb * 0.6 + 5, -20, 32) * loose;
      const wings = beat(beats);
      const scale = mix(near, size, 1 - (1 - clamp(passed / 0.3)) ** 2) * mix(1, 0.82, passed);
      // Each push lifts the body, and it sinks while the wings go up.
      const bob = Math.cos(beats * 2 * Math.PI) * 90 * scale * loose;
      const [x, y] = [on(xs, at), on(ys, at) + bob];
      bird.setAttribute(
        "transform",
        `translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(-pitch).toFixed(2)}) scale(${(-scale).toFixed(4)} ${scale.toFixed(4)}) translate(${-SHOULDER[0]} ${-SHOULDER[1]})`,
      );
      const [behind, front, fan] = [wing(wings, false), wing(wings, true), tail(wings.fan)];
      farEdge?.setAttribute("d", behind.edge);
      farQuills?.setAttribute("d", behind.quills);
      // The lines of a wing that is seen from its edge lie on each other, so they are finer.
      farEdge?.setAttribute("stroke-width", fine(behind.open));
      nearEdge?.setAttribute("stroke-width", fine(front.open));
      nearEdge?.setAttribute("d", front.edge);
      nearQuills?.setAttribute("d", front.quills);
      tailEdge?.setAttribute("d", fan.edge);
      tailQuills?.setAttribute("d", fan.quills);
      const held = paper(pitch * 0.8 + mix(8, 26, passed) + Math.sin(beats * 2 * Math.PI - 1) * 7);
      sheet?.setAttribute("d", held.sheet);
      words?.setAttribute("d", held.words);
      requestAnimationFrame(draw);
    };
    draw(started);
  });
}
