// What is different between two resumes, for a person to read: which line became which, and which words.
import type { ResumeChange, ResumeDocument } from "@/contract/schema";
import { cleanDocument, texts } from "./document";
import { shareFrom, stemsOf } from "./words";

const LEAST = 0.5;

/**
 * Which old entry each new one comes from, or null: the one it shares the most words with, and at least half of its
 * own. No old entry is given twice.
 */
export const origins = (before: unknown[], after: unknown[]): (number | null)[] => {
  const stems = (entries: unknown[]) =>
    entries.map((entry) =>
      stemsOf(
        texts(entry)
          .map(([, text]) => text)
          .join(" "),
      ),
    );
  const [old, now] = [stems(before), stems(after)];
  // Best first; between equals the one in the same place.
  const wanted = now.map((words, at) =>
    old
      .map((source, from) => ({ from, share: shareFrom(words, source), back: shareFrom(source, words) }))
      .filter(({ share }) => share >= LEAST)
      .sort((a, b) => b.share + b.back - a.share - a.back || Math.abs(a.from - at) - Math.abs(b.from - at)),
  );
  const takenBy = new Map<number, number>();
  // An entry may take another's origin when that other one has a second choice, so none goes without needlessly.
  const settle = (at: number, seen: Set<number>): boolean =>
    (wanted[at] ?? []).some(({ from }) => {
      if (seen.has(from)) return false;
      seen.add(from);
      const holder = takenBy.get(from);
      if (holder !== undefined && !settle(holder, seen)) return false;
      takenBy.set(from, at);
      return true;
    });
  // Those surest of where they come from choose first.
  const order = [...now.keys()].sort((a, b) => (wanted[b]?.[0]?.share ?? 0) - (wanted[a]?.[0]?.share ?? 0));
  for (const at of order) settle(at, new Set());
  const from = new Map([...takenBy].map(([source, at]) => [at, source]));
  return now.map((_, at) => from.get(at) ?? null);
};

const inWords = (value: unknown): string | null =>
  texts(value)
    .map(([, text]) => text)
    .join(", ") || null;

const compare = (before: unknown, after: unknown, path: string): ResumeChange[] => {
  if (JSON.stringify(before) === JSON.stringify(after)) return [];
  const whole = { path, before: inWords(before), after: inWords(after) };
  if (Array.isArray(before) && Array.isArray(after))
    // The words of one skill are too few to tell where it comes from: the row is compared as one line.
    return path.endsWith(".keywords") ? [whole] : compareLists(before, after, path);
  if (before && after && typeof before === "object" && typeof after === "object")
    return Object.keys(after).flatMap((key) =>
      compare(before[key as keyof object], after[key as keyof object], path ? `${path}.${key}` : key),
    );
  return whole.before === whole.after ? [] : [whole];
};

const compareLists = (before: unknown[], after: unknown[], path: string): ResumeChange[] => {
  const from = origins(before, after);
  const kept = from.filter((source) => source !== null);
  const changes = after.flatMap((entry, at) => {
    const source = from[at] ?? null;
    return source === null
      ? [{ path: `${path}.${at}`, before: null, after: inWords(entry) }]
      : compare(before[source], entry, `${path}.${at}`);
  });
  const gone = before.flatMap((entry, at) =>
    kept.includes(at) ? [] : [{ path: `${path}.${at}`, before: inWords(entry), after: null }],
  );
  if (kept.every((source, at) => at === 0 || source > (kept[at - 1] ?? 0))) return [...changes, ...gone];
  const lines = (sources: number[]) => sources.map((source) => inWords(before[source])).join("\n");
  const moved = { path, before: lines([...kept].sort((a, b) => a - b)), after: lines(kept) };
  return [moved, ...changes, ...gone];
};

/**
 * Every change from one resume to another. `path` is the place in the new resume, or in the old one for what was left
 * out (`after` is null). A path that names a whole list ("work.0.highlights") says that its lines were put in another
 * order: one line of text for each.
 */
export const changesBetween = (before: ResumeDocument, after: ResumeDocument): ResumeChange[] =>
  compare(cleanDocument(before), cleanDocument(after), "").filter((change) => change.before !== change.after);

/** The name of a change. A line that was left out and one that was changed may have the same path. */
export const changeKey = ({ path, after }: Pick<ResumeChange, "path" | "after">): string =>
  `${after === null ? "-" : "+"}${path}`;

/** The new resume without the changes whose keys are given: in those places it says what the old one did. */
export const withoutChanges = (
  before: ResumeDocument,
  after: ResumeDocument,
  dropped: ReadonlySet<string>,
): ResumeDocument => {
  // As it is, also with a space at the end: someone may be typing in it.
  if (dropped.size === 0) return after;
  const isDropped = (path: string, now: string | null) => dropped.has(changeKey({ path, after: now }));
  const restore = (old: unknown, now: unknown, path: string): unknown => {
    if (JSON.stringify(old) === JSON.stringify(now)) return now;
    if (Array.isArray(old) && Array.isArray(now) && !path.endsWith(".keywords")) return restoreList(old, now, path);
    if (old && now && typeof old === "object" && typeof now === "object" && !Array.isArray(now))
      return Object.fromEntries(
        Object.entries(now).map(([key, value]) => [
          key,
          restore(old[key as keyof object], value, path ? `${path}.${key}` : key),
        ]),
      );
    return isDropped(path, inWords(now)) ? old : now;
  };
  const restoreList = (old: unknown[], now: unknown[], path: string): unknown[] => {
    const from = origins(old, now);
    let entries = now.flatMap((entry, at): { source: number | null; entry: unknown }[] => {
      const source = from[at] ?? null;
      if (source !== null) return [{ source, entry: restore(old[source], entry, `${path}.${at}`) }];
      return isDropped(`${path}.${at}`, inWords(entry)) ? [] : [{ source, entry }];
    });
    if (isDropped(path, "")) {
      const inOrder = entries
        .filter(({ source }) => source !== null)
        .sort((a, b) => Number(a.source) - Number(b.source));
      entries = entries.map((one) => (one.source === null ? one : (inOrder.shift() ?? one)));
    }
    old.forEach((entry, source) => {
      if (from.includes(source) || !isDropped(`${path}.${source}`, null)) return;
      // Back to where it stood: after the last of those that came before it.
      const last = entries.reduce(
        (max, one) => (one.source !== null && one.source < source ? Math.max(max, one.source) : max),
        -1,
      );
      entries.splice(entries.findIndex((one) => one.source === last) + 1, 0, { source, entry });
    });
    return entries.map(({ entry }) => entry);
  };
  return restore(cleanDocument(before), cleanDocument(after), "") as ResumeDocument;
};

export interface Piece {
  text: string;
  kind: "same" | "removed" | "added";
}

const MOST_COMPARED = 1_000_000;

/** One change word by word, to show what is new inside a line. The pieces hold the spaces between them. */
export const wordChanges = ({ before, after }: Pick<ResumeChange, "before" | "after">): Piece[] => {
  const split = (text: string | null) => text?.match(/\S+\s*/g) ?? [];
  const [old, now] = [split(before), split(after)];
  if (old.length * now.length > MOST_COMPARED)
    return [
      { kind: "removed", text: before ?? "" },
      { kind: "added", text: after ?? "" },
    ];
  const same = (a = "", b = "") => a.trim() === b.trim();
  // longest[i][j]: how many words old.slice(i) and now.slice(j) have in common, in order.
  const longest = Array.from({ length: old.length + 1 }, () => new Array<number>(now.length + 1).fill(0));
  const at = (i: number, j: number) => longest[i]?.[j] ?? 0;
  for (let i = old.length - 1; i >= 0; i--)
    for (let j = now.length - 1; j >= 0; j--)
      (longest[i] as number[])[j] = same(old[i], now[j]) ? at(i + 1, j + 1) + 1 : Math.max(at(i + 1, j), at(i, j + 1));
  const pieces: Piece[] = [];
  const add = (kind: Piece["kind"], text = "") => {
    const last = pieces.at(-1);
    if (last?.kind === kind) last.text += text;
    else pieces.push({ kind, text });
  };
  let [i, j] = [0, 0];
  while (i < old.length || j < now.length) {
    if (i < old.length && j < now.length && same(old[i], now[j])) {
      add("same", now[j++]);
      i++;
    } else if (j >= now.length || (i < old.length && at(i + 1, j) >= at(i, j + 1))) add("removed", old[i++]);
    else add("added", now[j++]);
  }
  return pieces;
};
