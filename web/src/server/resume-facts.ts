// What a resume says about its owner, read by rules. Each is a suggestion for the person to check, so a rule that is not
// sure says nothing.
import type { ResumeUploaded } from "../contract/schema";
import { isEmail, webAddress } from "./details";
import type { PdfText } from "./pdf-text";
import { cleanLine } from "./text";

const MONTH = "(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec|mär|mai|okt|dez)[a-zäé]*\\.?";
const DATE = `(?:${MONTH}\\s+|\\d{1,2}[/.])?(?:19|20)\\d{2}`;
const PERIOD = new RegExp(`${DATE}\\s*(?:-|–|—|to|bis)\\s*(?:${DATE}|present|now|today|current|heute)`, "i");
const ROLE =
  /\b(engineer|developer|programmer|architect|scientist|analyst|designer|researcher|manager|director|lead|head|officer|administrator|consultant|specialist|coordinator|assistant|associate|accountant|auditor|bookkeeper|controller|recruiter|nurse|physician|therapist|pharmacist|technician|mechanic|electrician|operator|driver|teacher|lecturer|tutor|professor|writer|editor|journalist|translator|marketer|strategist|planner|representative|clerk|cashier|supervisor|chef|cook|barista|intern|paralegal|lawyer|attorney|counsel|entwickler(?:in)?|ingenieur(?:in)?|berater(?:in)?|leiter(?:in)?)\b/i;
const HEADING =
  /\b(resume|résumé|curriculum|vitae|cv|lebenslauf|profile|summary|objective|experience|education|skills|contact|projects|about|page)\b/i;
const PARTICLES = new Set([
  "van",
  "von",
  "de",
  "da",
  "di",
  "del",
  "della",
  "der",
  "den",
  "la",
  "le",
  "bin",
  "al",
  "el",
]);

// Far more than a resume has. The patterns below can take the square of a line's length, and a file can be made for that.
const MOST_CHARACTERS = 100_000;
const LONGEST_LINE = 1000;
const MOST_LINKS = 200;

const cutToRead = (line: string) => cleanLine(line.slice(0, LONGEST_LINE));

export function factsOf(read: PdfText): ResumeUploaded["suggestions"] {
  const lines = read.text.slice(0, MOST_CHARACTERS).split("\n").map(cutToRead).filter(Boolean);
  const links = read.links.slice(0, MOST_LINKS).map(cutToRead);
  // Contact details stand at the top. Further down, numbers and addresses belong to employers and referees.
  const top = lines.slice(0, 15);
  const written = top.join(" ").match(/\b(?:https?:\/\/)?[\w-]+(?:\.[\w-]+)+\/?[^\s|,;()]*/gi) ?? [];
  // One that ends in a hyphen goes on in the next line.
  const addresses = [...links, ...written.filter((address) => !/[-_]$/.test(address))];
  const facts = {
    ...nameIn(top.slice(0, 6)),
    email: emailIn(top, links),
    phone: phoneIn(top, links),
    linkedin: first(addresses, (address) =>
      /linkedin\.com\/in\//i.test(address) ? on(address, "linkedin.com") : null,
    ),
    github: first(addresses, (address) =>
      /github\.com\/[\w-]+\/?$/i.test(address) ? on(address, "github.com") : null,
    ),
    website: first(links, ownSite),
    titles: titlesIn(lines),
  };
  return Object.fromEntries(Object.entries(facts).filter(([, fact]) => fact && fact.length > 0));
}

function first<T>(items: T[], find: (item: T) => string | null): string | undefined {
  for (const item of items) {
    const found = find(item);
    if (found) return found;
  }
}

const on = (address: string, home: string) => webAddress(address.replace(/[.,;]+$/, ""), home);

/** A link at the very end of a domain is someone's own page. A longer one is more likely a project or an employer. */
function ownSite(link: string): string | null {
  if (!/^https?:/i.test(link) || /linkedin\.com|github\.com|google\.com|mailto/i.test(link)) return null;
  const address = webAddress(link, null);
  return address && new URL(address).pathname.length <= 1 ? address : null;
}

function emailIn(top: string[], links: string[]): string | undefined {
  const written = top.join(" ").match(/[\w.%+-]+@[\w-]+(?:\.[\w-]+)+/g) ?? [];
  const linked = links.filter((link) => /^mailto:/i.test(link)).map((link) => link.slice(7).split("?")[0] ?? "");
  return [...written, ...linked].find(isEmail);
}

function phoneIn(top: string[], links: string[]): string | undefined {
  const written = top.flatMap((line) => line.replace(PERIOD, " ").match(/\+?\(?\d[\d\s().\-/]{6,18}\d/g) ?? []);
  const linked = links.filter((link) => /^tel:/i.test(link)).map((link) => link.slice(4));
  return [...written, ...linked]
    .map((number) => number.trim())
    .find((number) => {
      const digits = number.replace(/\D/g, "").length;
      return digits >= 9 && digits <= 15;
    });
}

function nameIn(lines: string[]): { firstName?: string; lastName?: string } {
  for (const line of lines) {
    const name = line.split(/[|,•·]/)[0]?.trim() ?? "";
    const words = name.split(" ");
    if (words.length < 2 || words.length > 5 || ROLE.test(name) || HEADING.test(name)) continue;
    const looksRight = words.every((word) => /^\p{Lu}[\p{L}.'’-]*$/u.test(word) || PARTICLES.has(word.toLowerCase()));
    if (!looksRight || !words.every((word) => word.length < 30)) continue;
    const written = name === name.toUpperCase() ? words.map(capitalized) : words;
    const particle = written.findIndex((word, at) => at > 0 && PARTICLES.has(word.toLowerCase()));
    const last = particle > 0 ? particle : written.length - 1;
    return { firstName: written.slice(0, last).join(" "), lastName: written.slice(last).join(" ") };
  }
  return {};
}

const capitalized = (word: string) =>
  word.toLowerCase().replace(/(^|[-'’])(\p{L})/gu, (_, before, letter) => before + letter.toUpperCase());

/** The titles beside dates, newest first as resumes have them, or else the one under the name. */
function titlesIn(lines: string[]): string[] {
  const titles = new Map<string, string>();
  for (const [at, line] of lines.entries()) {
    if (!PERIOD.test(line) || /^[•·\-–*]/.test(line)) continue;
    const near = [line.replace(PERIOD, " "), lines[at - 1] ?? "", lines[at + 1] ?? ""];
    const title = near.map(titleOf).find(Boolean);
    if (title && !titles.has(title.toLowerCase())) titles.set(title.toLowerCase(), title);
    if (titles.size === 3) break;
  }
  if (titles.size > 0) return [...titles.values()];
  const headline = lines.slice(1, 4).map(titleOf).find(Boolean);
  return headline ? [headline] : [];
}

function titleOf(line: string): string | null {
  if (/^[•·\-–*]/.test(line)) return null;
  const part = line.split(/\s[|–—·•-]\s|,|\(|\t| at | bei /).map((piece) => piece.trim().replace(/[\s|–—·•:-]+$/, ""));
  const title = part.find((piece) => ROLE.test(piece)) ?? "";
  return title.length >= 4 && title.length <= 60 && title.split(" ").length <= 6 && !/[.!?]$/.test(title)
    ? title
    : null;
}
