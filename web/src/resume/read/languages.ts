// Spoken languages. Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).

/** So that a "Languages" list of Java and Python stays with the skills. */
const SPOKEN = new Set(
  "english spanish french german italian portuguese chinese mandarin cantonese japanese korean hindi arabic russian dutch swedish norwegian danish finnish polish czech slovak hungarian romanian bulgarian greek turkish hebrew persian farsi urdu bengali bangla punjabi tamil telugu marathi gujarati kannada malayalam vietnamese thai indonesian malay tagalog filipino swahili ukrainian serbian croatian bosnian slovenian lithuanian latvian estonian catalan basque galician irish welsh afrikaans amharic yoruba hausa igbo zulu nepali sinhala burmese khmer mongolian kazakh uzbek azerbaijani georgian armenian albanian macedonian icelandic maltese luxembourgish latin español espanol français francais deutsch italiano português portugues nederlands englisch französisch spanisch italienisch portugiesisch polnisch russisch türkisch arabisch chinesisch niederländisch tschechisch ukrainisch rumänisch ungarisch griechisch schwedisch dänisch inglés anglais inglese".split(
    " ",
  ),
);
const FLUENCY =
  /^(native|speaker|fluent|fluency|basic|conversational|intermediate|advanced|professional|elementary|beginner|working|bilingual|proficient|proficiency|limited|full|mother|tongue|level|good|excellent|muttersprache|muttersprachler|fließend|verhandlungssicher|grundkenntnisse|gut|[abc][12])$/i;
const FLUENCY_FIRST =
  /^(native|fluent|basic|conversational|intermediate|advanced|professional|elementary|beginner)\s+(.+)$/i;

interface Spoken {
  language: string;
  fluency?: string;
}

const isSpoken = (name: string) =>
  name
    .toLowerCase()
    .split(/\s+/)
    .some((word) => SPOKEN.has(word));

/** "Native speaker", "C1", not "Basic Python". */
const isFluency = (text: string) => {
  const words = text
    .replace(/[()[\],.:;–—-]/g, " ")
    .split(" ")
    .filter(Boolean);
  return words.length > 0 && words.length <= 4 && words.every((word) => FLUENCY.test(word));
};

/** "English (Native)", "Spanish – B2", "German: basic", "Native English", "German Native speaker". */
const languageOf = (raw: string): Spoken | undefined => {
  const item = raw.replace(/[.;]+$/, "").trim();
  const [, level, named] = FLUENCY_FIRST.exec(item) ?? [];
  if (named && isSpoken(named)) return { language: named, fluency: level };
  const match = /^(\p{L}+(?: \p{L}+)?)\s*(?:\(([^)]+)\)|[:–—-]\s*(.+))?$/u.exec(item);
  if (match?.[1] && isSpoken(match[1])) return { language: match[1], fluency: (match[2] ?? match[3])?.trim() };
  const [first = "", ...rest] = item.split(" ");
  return isSpoken(first) && isFluency(rest.join(" ")) ? { language: first, fluency: rest.join(" ") } : undefined;
};

/** "German — Native speaker English — Full professional": split before each language after the first. */
const apart = (item: string): string[] => {
  const words = item.split(" ");
  const starts = words.flatMap((word, i) =>
    i > 0 &&
    isSpoken(word.replace(/[^\p{L}]/gu, "")) &&
    !/^[(:–—-]/.test(word) &&
    !/^(and|&|or|und|y|et|e)$/i.test(words[i - 1] ?? "")
      ? [i]
      : [],
  );
  if (!starts.length || !isSpoken(words[0] ?? "")) return [item];
  const parts = [0, ...starts].map((at, index) => words.slice(at, starts[index]).join(" "));
  return parts.every(languageOf) ? parts : [item];
};

/** The items of a "Languages" section that are spoken, and the rest (Java, Python) for the skills. */
export const languagesOf = (items: string[]): { languages: Spoken[]; rest: string[] } => {
  const languages: Spoken[] = [];
  const rest: string[] = [];
  for (const item of items) {
    const [, fluency, named] =
      /^(?:i am |i'm )?(fluent|native|proficient|conversational)(?: speaker)? in (.+)$/i.exec(
        item.replace(/\.+$/, ""),
      ) ?? [];
    const all = named?.split(/\s*,\s*|\s+and\s+/).map(languageOf);
    if (all?.every((one) => one !== undefined)) {
      languages.push(...all.map((one) => ({ ...one, fluency })));
      continue;
    }
    for (const part of apart(item)) {
      const one = languageOf(part);
      const last = languages.at(-1);
      if (one) languages.push(one);
      // "German", then "Native speaker" on the next line.
      else if (last && !last.fluency && isFluency(part)) last.fluency = part;
      else rest.push(part);
    }
  }
  return { languages, rest };
};
