import { ApiError } from "@/contract/errors";
import type { ResumeDocument, ResumeLook } from "@/contract/schema";

export const emptyDocument = (): ResumeDocument => ({
  basics: {
    name: "",
    label: null,
    email: null,
    phone: null,
    url: null,
    summary: null,
    location: { city: null, region: null, countryCode: null },
    profiles: [],
  },
  work: [],
  education: [],
  skills: [],
  projects: [],
  certificates: [],
  languages: [],
});

const LIGATURES: Record<string, string> = {
  "\ufb00": "ff",
  "\ufb01": "fi",
  "\ufb02": "fl",
  "\ufb03": "ffi",
  "\ufb04": "ffl",
  "\ufb05": "st",
  "\ufb06": "st",
};

/** One line of plain text: what a PDF or a paste leaves behind (joined letters, icons, invisible marks) is gone. */
export const cleanText = (text: string): string =>
  text
    .normalize("NFC")
    .replace(/[\ufb00-\ufb06]/g, (letter) => LIGATURES[letter] ?? letter)
    .replace(/[\u2010\u2011]/g, "-")
    .replace(/[\p{Cc}\p{Zs}\p{Zl}\p{Zp}]+/gu, " ")
    .replace(/\p{C}|\p{Variation_Selector}/gu, "")
    .replace(/ {2,}/g, " ")
    .trim();

/** The same document with something done to every text in it. */
export const eachText = (document: ResumeDocument, change: (text: string) => string): ResumeDocument => {
  const walk = (value: unknown): unknown => {
    if (typeof value === "string") return change(value);
    if (Array.isArray(value)) return value.map(walk);
    if (value && typeof value === "object")
      return Object.fromEntries(Object.entries(value).map(([key, part]) => [key, walk(part)]));
    return value;
  };
  return walk(document) as ResumeDocument;
};

export const cleanDocument = (document: ResumeDocument): ResumeDocument => eachText(document, cleanText);

/** Every text in a document with its path, in order: ["work.0.position", "Nurse"]. */
export const texts = (value: unknown, path = ""): [string, string][] => {
  if (typeof value === "string") return value ? [[path, value]] : [];
  if (!value || typeof value !== "object") return [];
  return Object.entries(value).flatMap(([key, part]) => texts(part, path ? `${path}.${key}` : key));
};

export const lengthOf = (document: ResumeDocument): number =>
  texts(document).reduce((sum, [, text]) => sum + text.length, 0);

const MOST_CHARACTERS = 30_000;

/** About ten pages. The contract's limits for each field allow far more together, which would take seconds to draw. */
export const refuseTooLong = (document: ResumeDocument): void => {
  if (lengthOf(document) > MOST_CHARACTERS)
    throw new ApiError(422, "resume_too_long", "This resume is longer than ten pages. Shorten it and try again.");
};

export type Language = ResumeLook["language"];

export const labels = {
  en: {
    summary: "Summary",
    work: "Experience",
    education: "Education",
    projects: "Projects",
    skills: "Skills",
    certificates: "Certifications",
    languages: "Languages",
    grade: "Grade",
    present: "Present",
    title: "resume",
  },
  de: {
    summary: "Profil",
    work: "Berufserfahrung",
    education: "Ausbildung",
    projects: "Projekte",
    skills: "Kenntnisse",
    certificates: "Zertifikate",
    languages: "Sprachen",
    grade: "Note",
    present: "heute",
    title: "Lebenslauf",
  },
} satisfies Record<Language, Record<string, string>>;

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "2022-03" as people write it: "Mar 2022", "03/2022" in German. */
export const month = (date: string | null, language: Language): string => {
  const [year = "", number] = (date ?? "").split("-");
  if (!number) return year;
  return language === "de" ? `${number}/${year}` : `${MONTHS[Number(number) - 1] ?? ""} ${year}`.trim();
};

/** "Mar 2022 – Present". No end means it goes on. */
export const period = (start: string | null, end: string | null, language: Language): string => {
  if (!start) return month(end, language);
  if (start === end) return month(start, language);
  return `${month(start, language)} – ${end ? month(end, language) : labels[language].present}`;
};

/** Where they live: "London, UK", "Austin, TX". The country goes without saying after a US state. */
export const place = ({ city, region, countryCode }: ResumeDocument["basics"]["location"], language: Language) => {
  let country: string | undefined;
  if (countryCode && !(countryCode === "US" && region))
    try {
      country = new Intl.DisplayNames([language], { type: "region", style: "short" }).of(countryCode);
    } catch {
      country = countryCode;
    }
  return [city, region, country].filter(Boolean).join(", ");
};

/** An address as it is printed: "github.com/jdoe". */
export const shortUrl = (url: string) => url.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");

/** Where a printed address leads, or null when it is no web address: "javascript:" gets no link. */
export const linkTo = (url: string): string | null => {
  const full = /^https?:\/\//i.test(url) ? url : `https://${url}`;
  return URL.canParse(full) && /^https?:\/\/[^\s/]+\.[^\s]+$/i.test(full) ? full : null;
};

const LETTERS: Record<string, string> = {
  ł: "l",
  Ł: "L",
  ß: "ss",
  ø: "o",
  Ø: "O",
  đ: "d",
  Đ: "D",
  ı: "i",
  æ: "ae",
  Æ: "Ae",
  œ: "oe",
  Œ: "Oe",
};

/** "Zofia-Wojcik.pdf": some sites refuse a file whose name has other letters. */
export function fileNameFor(document: ResumeDocument): string {
  const name = document.basics.name
    .replace(/[łŁßøØđĐıæÆœŒ]/g, (letter) => LETTERS[letter] ?? letter)
    .normalize("NFD")
    .replace(/\p{M}/gu, "");
  // A name in another script has none of these letters, and half of one is worse than none.
  const plain = /^[a-z .,'’-]+$/i.test(name) ? name.match(/[a-z]+/gi) : null;
  return `${plain?.join("-").slice(0, 80) ?? "Resume"}.pdf`;
}
