// How the checks on a tailored resume see a text: its words, its numbers and what in it reads like a name.

const WORD = /(?<![\p{L}\p{N}])\.?[\p{L}\p{N}](?:[\p{L}\p{N}.'’]*[\p{L}\p{N}])?[+#]*/gu;

export interface Word {
  /** As written: "Node.js". */
  text: string;
  /** To compare with: "nodejs". */
  key: string;
  /** The first word of a sentence has a capital whatever it means. */
  first: boolean;
}

/** The same word however it is written: "Node.js" and "NodeJS", "API" and "APIs", "Ana" and "Ana's". */
export const keyOf = (word: string): string =>
  word
    .replace(/['’]s$/u, "")
    .replace(/^(\p{Lu}{2,})s$/u, "$1")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}+#]/gu, "");

export const wordsOf = (text: string): Word[] =>
  [...text.matchAll(WORD)].map(({ 0: word, index }) => ({
    text: word,
    key: keyOf(word),
    first: index === 0 || /(?:^|[.!?]\s+)[\s"“„(]*$/u.test(text.slice(Math.max(0, index - 6), index)),
  }));

const FEW = new Set(
  (
    "a an the and or of in on at to for from with by as is are was were be been it its this that these those their our my " +
    "i we they he she his her who which while when than then so into over per via also not no but all each every more most " +
    "per both through across within between using used new including " +
    "der die das den dem des ein eine einer eines einem einen und oder von vom mit für in im an am auf aus bei beim bis zu zur zum " +
    "als ist sind war wurde wurden sich nach vor über unter durch sowie auch nicht pro je ich wir"
  ).split(" "),
);

/** "training", "trained" and "trains" are one word here. Rough, and good enough to see where a sentence comes from. */
const stem = (key: string): string => key.replace(/(?<=.{3})(ing|ed|es|en|er|e|s|n)$/u, "").slice(0, 6);

/** The words that carry a text's meaning, each once. */
export const stemsOf = (text: string): Set<string> =>
  new Set(
    wordsOf(text)
      .filter(({ key }) => key && !FEW.has(key))
      .map(({ key }) => stem(key)),
  );

/** How much of a text is found in a source, from 0 to 1. */
export const shareFrom = (text: Set<string>, source: Set<string>): number =>
  text.size === 0 ? 0 : [...text].filter((word) => source.has(word)).length / text.size;

/** Nouns have a capital in German, so there a capital says nothing about a name. */
export const isGerman = (text: string): boolean => {
  const count = (words: string) => text.match(new RegExp(`\\b(?:${words})\\b`, "gi"))?.length ?? 0;
  return count("und|der|die|das|mit|für|von|bei|im|zur|zum|des") > count("and|the|with|for|of|to|at|by");
};

// ---------------------------------------------------------------- numbers

const UNITS =
  "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen";
const EINER =
  "eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn siebzehn";
const TENS = "twenty thirty forty fifty sixty seventy eighty ninety";
const ZEHNER = "zwanzig dreißig vierzig fünfzig sechzig siebzig achtzig neunzig";

const NUMBER_WORDS = new Map<string, number>([
  ...[UNITS, EINER].flatMap((words) => words.split(" ").map((word, at) => [word, at + 1] as const)),
  ...[TENS, ZEHNER].flatMap((words) => words.split(" ").map((word, at) => [word, (at + 2) * 10] as const)),
  ["eighteen", 18],
  ["achtzehn", 18],
  ["nineteen", 19],
  ["neunzehn", 19],
  ["dozen", 12],
  ["dutzend", 12],
]);
// "one of the" and "eins" say no number.
NUMBER_WORDS.delete("one");
NUMBER_WORDS.delete("eins");

const SCALES: [RegExp, number][] = [
  [/^(hundred|hundert)$/, 1e2],
  [/^(k|thousand|tausend|tsd)$/, 1e3],
  [/^(m|mm|mio|mn|million|millions|millionen)$/, 1e6],
  [/^(b|bn|mrd|billion|billions|milliarde|milliarden)$/, 1e9],
];
const CURRENCIES: [RegExp, string][] = [
  [/^(\$|usd|dollars?)$/, "$"],
  [/^(€|eur|euros?)$/, "€"],
  [/^(£|gbp|pounds?)$/, "£"],
];
const TIMES: [RegExp, string][] = [
  [/\b(doubl(e|ed|es|ing)|twice|twofold|verdoppel\p{L}*|doppelt\p{L}*)(?!\p{L})/giu, " 2x "],
  [/\b(tripl(e|ed|es|ing)|threefold|verdreifach\p{L}*|dreifach\p{L}*)(?!\p{L})/giu, " 3x "],
  [/\b(half|halved|halves|halving|halbier\p{L}*|hälfte)(?!\p{L})/giu, " 0.5x "],
];

const AMOUNT = new RegExp(
  [
    /(?<more>(?<!\p{L})(?:over|more than|at least|above|exceed(?:ing|ed|s)?|upwards of|über|mehr als|mindestens)\s+)?/u,
    /(?<less>(?<!\p{L})(?:up to|nearly|almost|under|below|less than|fewer than|bis zu|fast|knapp|unter|weniger als)\s+)?/u,
    /(?<before>[$€£]|\b(?:usd|eur|gbp)\b)?\s?/u,
    /(?<![\p{L}\p{N}])(?<digits>\d+(?:[.,'’]\d+)*)/u,
    /(?:[\s-]?(?<scale>hundred|hundert|k|thousand|tausend|tsd|mm?|mio|mn|millions?|millionen|bn?|mrd|billions?|milliarden?)(?!\p{L})\.?)?/u,
    /(?<plus>\s?\+)?/u,
    /(?:[\s-]?(?<after>%|[$€£]|x(?!\p{L})|percent(?:age)?|pct|prozent|usd|eur|gbp|dollars?|euros?|pounds?)(?!\p{L}))?/u,
    /(?<plusAfter>\+)?/u,
  ]
    .map((part) => part.source)
    .join(""),
  "giu",
);

/** Amounts without a number, which have to be there in the same words. */
const LOOSE =
  /\b(dozens|hundreds|thousands|millions|billions|dutzende|hunderte|tausende|\w+fold|(a|one|two|three|ein|zwei|drei)[\s-](thirds?|quarters?(?= of)|drittel|viertel))\b(?!-)/gi;

/** "1,900", "1.900" and "1900" are one number, and so are "3,7" and "3.7". */
const plain = (digits: string): string => {
  const whole = /^\d{1,3}([.,'’]\d{3})+$/.test(digits) ? digits.replace(/\D/g, "") : digits.replace(/[,'’]/g, ".");
  return Number.isNaN(Number(whole)) ? whole : String(Number(whole));
};

export interface Amount {
  text: string;
  /** With its unit: "1900", "40%", "$1200000", "2x", "dozens". */
  value: string;
  /** "50+" and "over 50" are 1, "up to 50" and "almost 50" are -1. */
  bound: -1 | 0 | 1;
}

/** Every number a text states, in digits or in words. */
export const amountsOf = (text: string): Amount[] => {
  let digits = text;
  for (const [words, times] of TIMES) digits = digits.replace(words, times);
  digits = digits
    .replace(/\ba(?=\s(hundred|thousand|million|billion|dozen)\b)/gi, "1")
    .replace(/1(?=\sdozen\b)/gi, "")
    .replace(/(?<!\p{L})\p{L}+(?:-\p{L}+)?(?!\p{L})/gu, (word) => {
      const [one = "", other] = word.toLowerCase().split("-");
      const value = NUMBER_WORDS.get(one);
      if (value === undefined) return word;
      const more = other === undefined ? 0 : other === "one" ? 1 : NUMBER_WORDS.get(other);
      if (more === undefined) return `${value}-${other}`;
      return value >= 20 && more < 10 ? String(value + more) : other ? `${value} ${more}` : String(value);
    });
  const found: Amount[] = [];
  for (const match of digits.matchAll(AMOUNT)) {
    const { more, less, before, digits: number = "", scale, plus, after, plusAfter } = match.groups ?? {};
    const by = SCALES.find(([name]) => name.test(scale?.toLowerCase() ?? ""))?.[1];
    const value = by ? String(Math.round(Number(plain(number)) * by * 100) / 100) : plain(number);
    const unit = (before ?? after ?? "").toLowerCase();
    const currency = CURRENCIES.find(([name]) => name.test(unit))?.[1] ?? "";
    const suffix = unit === "x" ? "x" : unit && !currency ? "%" : "";
    found.push({
      text: match[0].trim(),
      value: `${currency}${value}${suffix}`,
      bound: more || plus || plusAfter ? 1 : less ? -1 : 0,
    });
  }
  for (const [many] of text.matchAll(LOOSE)) found.push({ text: many, value: many.toLowerCase(), bound: 0 });
  return found;
};
