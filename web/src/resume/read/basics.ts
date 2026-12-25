// Who the resume is about, from the lines over its first heading.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { isPlace, isPlaceWord, splitPlace } from "./places";

/** Words that make a line a job title: "Education & Outreach Manager", "Einkaufsleiterin". */
export const TITLE =
  /\b(engineer|developer|manager|programmer|designer|analyst|nurse|teacher|director|lead|head|specialist|consultant|assistant|intern|officer|scientist|architect|accountant|associate|representative|coordinator|administrator|technician|writer|editor|chef|electrician|therapist|pharmacist|lawyer|paralegal|recruiter|advocate|founder|owner|president|vp|executive|supervisor|researcher|fellow|professor|lecturer|tutor|planner|auditor|controller|strategist|producer|physician|secretary|receptionist|clerk|mechanic|operator|driver|cashier|barista|buyer|\p{L}*(leiter|entwickler|ingenieur|berater|assistent|mitarbeiter|pfleger|lehrer|einkäufer|verkäufer|mechaniker|techniker|bearbeiter|kaufmann|kauffrau)(in)?)\b/iu;

const EMAIL = /(?<![\w.+-])[\w.+-]+@[\w-]+(\.[\w-]+)+/;
const PHONE = /\+?\(?\d[\d ()./-]{6,}\d/g;
const URL =
  /(?<![\w.-])(https?:\/\/)?(www\.)?[\w-]+(\.[\w-]+)+\/[^\s|,;]*|\bhttps?:\/\/[^\s|,;]+|(?<![\w@.-])([a-z\d-]+\.)+(com|org|net|io|dev|app|co|me|ai|info|page|site|tech|eu|de|uk|fr|ca|us|ch|at|nl|es|it|pl|se|in|br)(?![\w@.-])/gi;

const isContact = (line: string) =>
  EMAIL.test(line) || phoneIn(line) !== undefined || /https?:\/\/|www\.|linkedin|github/i.test(line);

const phoneIn = (text: string) =>
  text
    .replace(URL, " ")
    .match(PHONE)
    ?.map((found) => found.trim())
    // Not a day of birth and not "2019 - 2021".
    .find(
      (found) => !/^\d{1,2}[./-]\d{1,2}[./-]\d{2,4}$|^\d{4}[ ./-]/.test(found) && found.replace(/\D/g, "").length > 6,
    );

const PARTICLES = new Set("de da del della der van von la le bin al dos du y".split(" "));

/** A person's name: two to five words with capitals, particles aside, and nothing else. */
export const looksLikeName = (line: string, evenTitles = false): boolean => {
  if (/^(curriculum vitae|r[eé]sum[eé]|cv)$/i.test(line)) return false;
  if (line.length > 50 || !/^\p{L}[\p{L}'’.-]*( \p{L}[\p{L}'’.-]*){1,4}$/u.test(line)) return false;
  // "Account Executive" is a headline, unless nothing else is a name: "Tom Head".
  if (!evenTitles && TITLE.test(line)) return false;
  const words = line.split(" ");
  const capital = (word: string) => /^\p{Lu}/u.test(word);
  return words.filter(capital).length >= 2 && words.every((word) => capital(word) || PARTICLES.has(word.toLowerCase()));
};

const NOT_NAMES =
  /^(resume|résumé|cv|curriculum|vitae|lebenslauf|portfolio|contact|email|phone|profile|about|summary|skills|experience|education)$/i;

/** "Rachel" over "Thompson": a name set large, a word to a line. */
const splitName = (top: string[]) => {
  const word = (text: string | undefined) =>
    text !== undefined &&
    /^\p{Lu}[\p{L}'’.-]+$/u.test(text) &&
    !NOT_NAMES.test(text) &&
    !isPlaceWord(text) &&
    !TITLE.test(text);
  const at = top
    .slice(0, 4)
    .findIndex((line, i) => word(line) && word(top[i + 1]) && looksLikeName(`${line} ${top[i + 1]}`));
  return at < 0 ? undefined : { at: at + 1, name: `${top[at]} ${top[at + 1]}` };
};

/** Before a comma, not a city: "Remote", a company, a school or a degree. */
const NOT_A_CITY =
  /^(remote|hybrid|worldwide)$|\b(corp|inc|ltd|llc|gmbh|plc|group|bsc|ba|bs|msc|ma|ms|mba|phd|bachelor|master)\b|\b(college|university|school|institute|academy)$|^(university|college|school) of\b/i;

export interface Basics {
  name?: string;
  label?: string;
  email?: string;
  phone?: string;
  url?: string;
  place?: string;
  profiles: { network: string; url: string }[];
}

export const NETWORKS: [string, RegExp][] = [
  ["LinkedIn", /linkedin\.com\//i],
  ["GitHub", /github\.com\//i],
  ["GitLab", /gitlab\.com\//i],
  ["Xing", /xing\.com\//i],
];

/** "Name: Dana Whitlock", as forms and German resumes write it. */
const CALLED =
  /^(name|address|phone|telephone|mobile|tel|e-?mail|website|anschrift|adresse|wohnort|telefon|mobil)\.?\s*[:|]\s*/i;

/** "12 Example Street, Austin, TX 78701", "Musterweg 1, 50667 Köln": the town, without the street. */
const townIn = (text: string) => {
  const line = text.replace(/\b([A-Z]{2}) \d{5}(-\d{4})?\b/, "$1");
  if (isPlace(line)) return NOT_A_CITY.test(line.split(",")[0]?.trim() ?? "") ? undefined : line;
  return splitPlace(line, NOT_A_CITY)?.location ?? /\b\d{4,5} (\p{Lu}[\p{L} -]+)$/u.exec(line)?.[1];
};

export const basicsOf = (header: string[], all: string): Basics => {
  // "Zofia Wójcik | Backend Engineer | London" on one line.
  const top = header.flatMap((labelled) => {
    const line = labelled.replace(CALLED, "");
    const parts = line.split(/\s+\|\s+/);
    return looksLikeName(parts[0] ?? "") ? parts : [line];
  });
  const whole = top.findIndex((line) => looksLikeName(line));
  const split = whole < 0 ? splitName(top) : undefined;
  const at = split?.at ?? (whole < 0 ? top.findIndex((line) => looksLikeName(line, true)) : whole);
  const name = split?.name ?? top[at];
  const label = (at < 0 ? [] : top.slice(at + 1)).find(
    (line) =>
      !isContact(line) &&
      !NOT_NAMES.test(line) &&
      // "Zurich, CH" under the name is where, not what.
      (TITLE.test(line) || !(line.includes(",") && townIn(line))) &&
      line.length <= 80 &&
      !/\d{4}/.test(line) &&
      !/^(curriculumvitae|r[eé]sum[eé]|cv\b|lebenslauf)/i.test(line.replace(/\s+/g, "")),
  );
  const urls = (
    top
      .map((line) => line.replace(EMAIL, " "))
      .join(" ")
      .match(URL) ?? []
  ).map((url) => (/^https?:/i.test(url) ? url : `https://${url}`));
  const parts = (line: string) =>
    line
      .replace(EMAIL, " | ")
      .replace(URL, " | ")
      .replace(PHONE, " | ")
      .split(/\s*[|•·/]\s*/)
      .map((part) => part.trim());
  // What is left of a line of contacts, "Madrid, ES", or a place on a line of its own.
  const beside = top
    .filter(isContact)
    .flatMap(parts)
    .find((part) => /^\p{Lu}[\p{L} .'-]*(, [\p{L} .'-]+)*$/u.test(part) && part.length <= 60);
  const alone = top
    .filter((line) => line !== name && line !== label)
    .flatMap(parts)
    .filter((part) => part.includes(",") && !TITLE.test(part))
    .map(townIn)
    .find(Boolean);
  return {
    name,
    label,
    email: EMAIL.exec(all)?.[0],
    phone: phoneIn(top.map((line) => line.replace(EMAIL, " ")).join(" | ")),
    url: urls.find((url) => !NETWORKS.some(([, host]) => host.test(url))),
    place: beside ?? alone,
    profiles: NETWORKS.flatMap(([network, host]) => {
      const url = urls.find((found) => host.test(found));
      return url ? [{ network, url }] : [];
    }),
  };
};
