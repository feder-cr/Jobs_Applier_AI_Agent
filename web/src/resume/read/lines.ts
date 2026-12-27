// A PDF's pieces of text as lines, in the order the PDF drew them. layout.ts decides which pieces go together.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { headingOf } from "./sections";

/** A run of text as PDF.js gives it; x and y are its baseline's start. */
export interface TextItem {
  str: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export const right = (item: TextItem) => item.x + item.width;

/**
 * A TextItem, where the PDF drew it (its place in the content stream) and
 * whether a space was drawn just before it, as an item of its own.
 */
export interface Placed extends TextItem {
  order: number;
  space: boolean;
}

/** A list's marker, which browsers draw after its item's text. */
export const MARKER = /^[•▪◦·*\-–■□●○◆◇►▸▶➢➤✓✔❖✦]$/u;

/** A line's items as drawn, with spaces where there are gaps. */
const joined = (line: Placed[]) => {
  const markers = line.filter((i) => MARKER.test(i.str.trim()));
  const leftmost = line.reduce((least, i) => Math.min(least, i.x), Number.POSITIVE_INFINITY);
  const lead = markers.filter((i) => i.x <= leftmost);
  const items = [...lead, ...line.filter((i) => !lead.includes(i))];
  return items
    .reduce((text, item, i) => {
      const before = items[i - 1];
      const gap = before ? item.x - right(before) : 0;
      const spaced =
        before !== undefined &&
        // A gap, or a jump back left (dates drawn after their title).
        (item.space || gap > Math.max(item.height, 1) * 0.15 || gap < -item.height) &&
        !/\s$/.test(text) &&
        !/^\s/.test(item.str);
      // Far apart, they are two things: a company at the left, its place at the right.
      const far = spaced && gap > item.height * 3 && ![before, item].some(({ str }) => MARKER.test(str.trim()));
      return text + (far ? " | " : spaced ? " " : "") + item.str;
    }, "")
    .trim();
};

export const blank = (item: TextItem) => item.str.trim().length === 0;

/** On one baseline, within half the smaller item (at least a point). */
const level = (a: TextItem, b: TextItem) => Math.abs(a.y - b.y) <= Math.max(Math.min(a.height, b.height) / 2, 1);

/**
 * A superscript: smaller, raised above the other's baseline, below its top
 * (a subscript is not: small text just under a line is often the next).
 */
const raised = (a: TextItem, b: TextItem) => {
  const [small, large] = a.height < b.height ? [a, b] : [b, a];
  return small.height <= large.height * 0.8 && small.y > large.y && small.y < large.y + large.height * 0.6;
};

/** Items on one baseline are a line ("Senior Account Manager", then its dates in a margin); a new baseline is the next. */
const streamLines = (items: Placed[]) => {
  const lines: Placed[][] = [];
  for (const item of [...items].sort((a, b) => a.order - b.order)) {
    const line = lines.at(-1);
    const last = line?.at(-1);
    const near = last !== undefined && (level(last, item) || raised(last, item));
    if (line && near) line.push(item);
    else lines.push([item]);
  }
  return lines;
};

const lineTop = (line: Placed[]) => line.reduce((most, i) => Math.max(most, i.y), Number.NEGATIVE_INFINITY);

/**
 * A column's lines top to bottom, keeping the order the PDF drew them in
 * where it already reads down: runs of lines that go down the page (or
 * barely up, as dates beside a two-line title do) are merged by height,
 * so a list drawn after the column moves up to where it sits.
 */
const downward = (lines: Placed[][]) => {
  const runs: Placed[][][] = [];
  for (const line of lines) {
    const run = runs.at(-1);
    const before = run?.at(-1);
    const height = line.reduce((most, i) => Math.max(most, i.height), 1);
    const up = before !== undefined && lineTop(line) > lineTop(before) + height * 2;
    if (run && !up) run.push(line);
    else runs.push([line]);
  }
  const merged: Placed[][] = [];
  for (;;) {
    const next = runs.reduce<Placed[][] | undefined>((best, run) => {
      const head = run[0];
      const top = best?.[0];
      if (head === undefined) return best;
      return top === undefined || lineTop(head) > lineTop(top) ? run : best;
    }, undefined);
    const line = next?.shift();
    if (line === undefined) return merged;
    merged.push(line);
  }
};

/**
 * A page's lines as drawn, but a section heading drawn after the text
 * under it goes back above that text, in its own column: some themes draw
 * each section's heading after its section.
 */
const left = (line: Placed[]) => line.reduce((least, i) => Math.min(least, i.x), Number.POSITIVE_INFINITY);

const lifted = (lines: Placed[][]) => {
  const out: Placed[][] = [];
  for (const line of lines) {
    const height = line.reduce((most, i) => Math.max(most, i.height), 1);
    const top = lineTop(line);
    // The lines just drawn under it: walking back from the last while they
    // sit below it, past dates to its right, not into a column to its left.
    let from = out.length;
    while (from > 0) {
      const l = out[from - 1];
      if (!l || lineTop(l) >= top || left(l) < left(line) - height * 2) break;
      from--;
    }
    const run = out.slice(from);
    // It goes above the nearest that starts where it starts, right under it.
    const aligned = (l: Placed[]) => Math.abs(left(l) - left(line)) <= height * 2;
    const nearest = run.reduce<number>(
      (best, l, i) => (aligned(l) && (best < 0 || lineTop(l) > lineTop(run[best] ?? l)) ? i : best),
      -1,
    );
    const under = run[nearest];
    const lift = under !== undefined && headingOf(joined(line)) !== undefined && top - lineTop(under) <= height * 4;
    if (lift) out.splice(from + nearest, 0, line);
    else out.push(line);
  }
  return out;
};

/** Lines as drawn (a page's late headings lifted); a column's top to bottom. */
export const linesOf = (items: Placed[], column = false): string[] =>
  (column ? downward(streamLines(items)) : lifted(streamLines(items))).map(joined).filter((line) => line.length > 0);

const CUT_LINK = /(?:https?:\/\/|(?<![\w@.-])(?:[\w-]+\.)+[a-z]{2,}\/)[^\s|,;]*-$/i;

/** A link that wrapped at one of its hyphens ("linkedin.com/in/jane-" / "example | Austin") in one piece again. */
export const wholeLinks = (lines: string[]): string[] => {
  const out: string[] = [];
  for (const line of lines) {
    const last = out.at(-1);
    // A heading, an address or another link after it starts something new.
    const goesOn = /^[a-z\d]/.test(line) && !headingOf(line) && !/^\S*(?:@|\.\w+\/|:\/\/)/.test(line);
    if (last && CUT_LINK.test(last) && goesOn) out[out.length - 1] = last + line;
    else out.push(line);
  }
  return out;
};
