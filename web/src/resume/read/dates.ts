// Dates as resumes write them, in the languages people send.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).

const pad = (month: number) => String(month).padStart(2, "0");

const ENGLISH =
  "jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?";
const ENGLISH_MONTH = new RegExp(`^(?:${ENGLISH})$`, "i");

/** Months in German, Spanish, French, Italian, Portuguese and Dutch, by number. */
const OTHERS = [
  "ene enero gen gennaio jan janeiro jänner jän januar januari janv janvier",
  "febbraio febrero februar februari fev fevereiro fevr févr fevrier février",
  "maart mar marco março mars marz märz marzo mrt mrz mär",
  "abr abril aprile avr avril",
  "mag maggio mai maio mayo mei",
  "giu giugno juin junho juni junio",
  "juil juillet julho juli julio lug luglio",
  "ago agosto aout août augustus",
  "septembre septiembre set setembro setiembre settembre",
  "octobre octubre okt oktober ott ottobre out outubro",
  "novembre noviembre",
  "dec déc decembre décembre dez dezember dezembro dic dicembre diciembre",
].map((names) => names.split(" "));

const plain = (word: string) => word.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const monthNumbers = new Map(OTHERS.flatMap((names, index) => names.map((name) => [plain(name), index + 1] as const)));

/** Months that are English words too: only in lower case, as those languages print them ("set 2018", "out. de 2019"). */
const ENGLISH_LIKE = /^(set|out|gen)$/i;

const monthOf = (word: string): number | undefined => {
  const name = plain(word).replace(/\.$/, "");
  if (ENGLISH_LIKE.test(name) && /^\p{Lu}/u.test(word)) return undefined;
  const english = ENGLISH_MONTH.test(name)
    ? "janfebmaraprmayjunjulaugsepoctnovdec".indexOf(name.slice(0, 3)) / 3 + 1
    : undefined;
  return monthNumbers.get(name) ?? english;
};

const dated = (year: string | undefined, month: number | undefined) =>
  year && month && month >= 1 && month <= 12 ? `${year}-${pad(month)}` : undefined;

/** "Jan 2020", "01/2020", "15 Jan 2020", "2021年2月" as 2020-01, and a year alone as the year. */
export const isoDate = (raw: string): string | undefined => {
  // "fev. de 2021", "marzo de 2018": Portuguese and Spanish put "de" in.
  const text = raw
    .trim()
    .replace(/\s+/g, " ")
    .replace(/^(\p{L}+\.?) de (\d{4})$/iu, "$1 $2");
  if (/^[12]\d{3}$/.test(text)) return text;
  const east = /^(\d{4})\s*[年년]\s*(\d{1,2})\s*[月월]$/.exec(text);
  if (east) return dated(east[1], Number(east[2]));
  const named =
    /^(?:\d{1,2}\.? )?(?<month>\p{L}+)\.?,? (?<year>[12]\d{3})$/iu.exec(text) ??
    /^(?<month>\p{L}+)\.? \d{1,2},? (?<year>[12]\d{3})$/iu.exec(text);
  if (named?.groups) return dated(named.groups.year, monthOf(named.groups.month ?? ""));
  // 15/03/2020 or 03/15/2020: the month when one number cannot be a month, else the year alone, because Europe writes
  // the day first and the US the month.
  const full = /^(\d{1,2})[/.](\d{1,2})[/.]([12]\d{3})$/.exec(text);
  if (full) {
    const [a, b] = [Number(full[1]), Number(full[2])];
    return dated(full[3], a > 12 ? b : b > 12 ? a : undefined) ?? full[3];
  }
  const numbers =
    /^(?<month>\d{1,2})[/.-](?<year>[12]\d{3})$/.exec(text) ??
    /^(?<year>[12]\d{3})[/.-](?<month>\d{1,2})(-\d{1,2})?$/.exec(text);
  return dated(numbers?.groups?.year, Number(numbers?.groups?.month));
};

const spelled = OTHERS.flat()
  .sort((a, b) => b.length - a.length)
  .join("|");
const MONTH = `(?:(?:${ENGLISH})(?![a-z])|(?<![a-zà-ÿ])(?:${spelled})(?![a-zà-ÿ]))\\.?`;
const WHEN = `(?:${MONTH},?\\s+(?:de\\s+)?)?(?:\\d{1,2}[/.]){0,2}(?:1[89]|20)\\d{2}(?:-\\d{2}|\\s*[年년]\\s*\\d{1,2}\\s*[月월])?`;
/** "Present" in the ways and languages people write it. */
const OPEN =
  "present|current|now|today|ongoing|(?:till|until|to)\\s+(?:date|now)|date\\b|actualidad|atualidade|presente|hoy|hoje|aujourd.?hui|pr[eé]sent|en cours|heute|jetzt|oggi|in corso|heden|現在|至今|현재";
const RANGE = new RegExp(`(?<start>${WHEN})\\s*(?:–|—|-|to|bis)\\s*(?<end>${WHEN}|${OPEN})`, "i");
export const STILL = new RegExp(`^(?:${OPEN})$`, "i");
/** The length some profiles print after the dates: "· 4 yrs 11 mos". */
const LENGTH = /^[·•]?\s*(\d+\s*(yrs?|mos?|years?|months?)\s*)+$/i;

const trimEnd = (text: string) => text.replace(/[\s(|,•·/–—-]+$/, "").trim();
const trimStart = (text: string) => text.replace(/^[\s)|,·–—-]+/, "").trim();

export interface Dates {
  before: string;
  after: string;
  startDate?: string;
  endDate?: string;
}

/** A range of dates in a line, with the text before and after it: "Engineer Feb 2022 – Present". */
export const dates = (line: string): Dates | undefined => {
  const match = RANGE.exec(line);
  if (!match?.groups) return undefined;
  const { start = "", end = "" } = match.groups;
  // "Set 2019 – 2020": a word, not September; the range starts at the year.
  const word = /^(\p{L}+)[.,]?\s+/u.exec(start);
  const lead = word?.[1] && ENGLISH_LIKE.test(word[1]) && /^\p{Lu}/u.test(word[1]) ? word[0].length : 0;
  const last = match.index + match[0].length;
  // The start of a word, not a date: "2019 – Presentation Lead", "– Nowak".
  if (/^[a-z]/i.test(end) && /[a-z]/.test(line.charAt(last))) return undefined;
  return {
    before: trimEnd(line.slice(0, match.index + lead)),
    after: trimStart(line.slice(last)).replace(LENGTH, "").trim(),
    startDate: isoDate(start.slice(lead)),
    endDate: STILL.test(end) ? undefined : isoDate(end),
  };
};

/** A single year in a line: "Until 2019", "2019BSc …". */
export const year = (line: string): Dates | undefined => {
  const match = /\s*(until\s+|to\s+|class of\s+)?((1[89]|20)\d{2})(?!\d)/i.exec(line);
  return match
    ? {
        before: line
          .slice(0, match.index)
          .replace(/[\s(|,–—-]+$/, "")
          .trim(),
        after: trimStart(line.slice(match.index + match[0].length)),
        endDate: match[2],
      }
    : undefined;
};

const MONTH_YEAR = `(?:${MONTH},?\\s+(?:1[89]|20)\\d{2}|\\d{1,2}/(?:1[89]|20)\\d{2}|(?:1[89]|20)\\d{2}-\\d{2})`;
const LEADING = new RegExp(`^(?<when>${MONTH_YEAR})(?:\\s+(?<rest>.*))?$`, "i");
const TRAILING = new RegExp(`^(?<rest>.*?)(?:\\s\\(?|\\()(?<when>${MONTH_YEAR})\\)?$`, "i");

/** A month and year at the end of a line, with the text before it: "Safe Pass, May 2024". */
export const lastMonth = (line: string): { before: string; date: string } | undefined => {
  const match = TRAILING.exec(line)?.groups;
  const date = match?.when && isoDate(match.when);
  return date ? { before: trimEnd(match.rest ?? ""), date } : undefined;
};

/** Words of a title or company: each with a capital, small words aside. */
const HEADED = /^[\p{Lu}\d]\S*(\s+([\p{Lu}\d&|–—-]\S*|of|and|the|for|de|y|et|und))*$/u;

/** A job still held, printed with its start only: "Senior Engineer Feb 2021". A short line, not a sentence. */
export const since = (line: string): Dates | undefined => {
  if (line.split(" ").length > 8 || /[.;!?]$/.test(line)) return undefined;
  const lead = LEADING.exec(line)?.groups;
  const found = lead ?? TRAILING.exec(line)?.groups;
  const startDate = found?.when ? isoDate(found.when) : undefined;
  if (!startDate) return undefined;
  const rest = found?.rest ?? "";
  // Not "Grew revenue in Mar 2020".
  if (rest && !HEADED.test(trimEnd(rest))) return undefined;
  return { before: lead ? "" : trimEnd(rest), after: lead ? trimStart(rest) : "", startDate };
};

/** A line that is only the end of a range: "2021", "Jan 2021", "Present". */
const END = new RegExp(`^(?:${WHEN}|${OPEN})\\.?$`, "i");

/** Lines with a range that wrapped ("Account Executive Mar 2018 – Jan" / "2021") joined back. */
export const unwrapped = (lines: string[]): string[] => {
  const out: string[] = [];
  for (const line of lines) {
    const last = out.at(-1);
    const joined = `${last} ${line}`;
    if (last && END.test(line) && /[–—-]\s*(\p{L}+\.?)?$/u.test(last) && !dates(last) && dates(joined))
      out[out.length - 1] = joined;
    else out.push(line);
  }
  return out;
};

/** Dates the PDF spaced out: "F E B 2 0 2 1 – P R E S E N T". */
export const unspaced = (line: string): string =>
  line
    .replace(/(?<![\p{L}\d])((?:\p{L}{1,3} ){1,8}\p{L}{1,3}) ((?:\d ){3}\d)(?![\p{L}\d])/gu, (all, letters, digits) => {
      const month = letters.replace(/ /g, "");
      return ENGLISH_MONTH.test(month) ? `${month} ${digits.replace(/ /g, "")}` : all;
    })
    .replace(/([–—-]\s*)((?:\p{L} ){2,}\p{L})(?!\p{L})/gu, (all, dash, word) => {
      const joined = word.replace(/ /g, "");
      return /^(present|current|now|today)$/i.test(joined) ? `${dash}${joined}` : all;
    });
