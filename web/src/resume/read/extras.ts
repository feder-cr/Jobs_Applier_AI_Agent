// Projects and certificates. Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { TITLE } from "./basics";
import { dates, lastMonth, year } from "./dates";
import { BULLET } from "./work";

/** What stands between the items of a list on one line; not a comma inside brackets. */
export const ITEMS = /\s*[,;•|·](?![^()]*\))\s*/;
const URL =
  /\b(?:https?:\/\/|www\.)[^\s()<>]+|(?<![\w.])[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|org|net|io|dev|app|co|ai|me|sh|so|xyz|edu|gov|info|page|site|tech|uk|de|fr|ca|au|in|nl|es|it|eu|ch|se|br|jp)\/[^\s()<>]*/;

/** Lines without their marks; one that starts in lower case goes on from the line before. */
export const entries = (lines: string[]): string[] => {
  const out: string[] = [];
  for (const line of lines) {
    const text = line.replace(BULLET, "").trim();
    if (text && !BULLET.test(line) && /^\p{Ll}/u.test(text) && out.length) out.push(`${out.pop()} ${text}`);
    else if (text) out.push(text);
  }
  return out;
};

/** "AWS Certified Developer, May 2022": the text and its date. */
const dated = (text: string): { text: string; date?: string } => {
  const range = dates(text);
  if (range) return { text: [range.before, range.after].filter(Boolean).join(" "), date: range.startDate };
  const month = lastMonth(text);
  if (month) return { text: month.before, date: month.date };
  const single = year(text);
  return single && !single.after ? { text: single.before, date: single.endDate } : { text };
};

const LEVEL =
  /^(associate|professional|foundation(al)?( level)?|practitioner|specialty|expert|advanced|(level|part) [ivx\d]+|[ivx]+)$/i;

export interface Certificate {
  name: string;
  issuer?: string;
  date?: string;
}

/** "CompTIA A+, CompTIA", "Safe Pass – SOLAS": the name and who issued it. */
const issued = (text: string): Certificate => {
  const suffixed = /,\s*(Inc|Ltd|LLC|LLP|PLC|GmbH|Corp|Co)\.?$/i.test(text);
  // "PMP, CSM, ITIL v4" is a list.
  const comma = !suffixed && text.split(/,\s+/).length === 2;
  for (const separator of [/\s+[–—|]\s+/, ...(comma ? [/,\s+/] : [])]) {
    const parts = text.split(separator);
    const issuer = parts.at(-1)?.trim() ?? "";
    if (
      parts.length > 1 &&
      /^\p{Lu}/u.test(issuer) &&
      issuer.split(" ").length <= 8 &&
      !LEVEL.test(issuer) &&
      // Still the name: "First Aid, CPR & AED Certified", "Oracle Certified Professional, Java SE 11 Developer".
      !/certif|licen[cs]/i.test(issuer) &&
      !TITLE.test(issuer)
    )
      return { name: text.slice(0, text.lastIndexOf(issuer)).replace(/[\s,–—|]+$/, ""), issuer };
  }
  return { name: text };
};

export const certificatesOf = (lines: string[]): Certificate[] =>
  entries(lines)
    .map(dated)
    .filter(({ text }) => text)
    .map(({ text, date }) => ({ ...issued(text), date }));

export interface Project {
  name: string;
  url?: string;
  date?: string;
  description?: string;
}

const web = (text: string) => {
  const url = URL.exec(text)?.[0]?.replace(/[).,;]+$/, "");
  return url && (/^https?:/i.test(url) ? url : `https://${url}`);
};

/** "Gitlytics | Python, Flask | June 2020 – Present", "Weather Bot (2021): tells the weather". */
const projectOf = (line: string): Project => {
  const range = dates(line);
  const written = (range ? [range.before, range.after].filter(Boolean).join(" | ") : line)
    .replace(URL, "")
    .replace(/\(\s*\)/g, "")
    .replace(/[\s|–—:(-]+$/, "");
  const whole = dated(written);
  const [, head = whole.text, said = ""] = /^(.+?)(?:\s+[|–—-]\s+|:\s+)(.+)$/.exec(whole.text) ?? [];
  const named = dated(head);
  return {
    name: named.text,
    url: web(line),
    date: range?.startDate ?? whole.date ?? named.date,
    description: said.trim() || undefined,
  };
};

export const projectsOf = (lines: string[]): Project[] => {
  const projects: Project[] = [];
  let bulleted = false;
  for (const line of lines) {
    const text = line.replace(BULLET, "").trim();
    const last = projects.at(-1);
    if (!text) continue;
    const more = (words: string) => {
      const before = last?.description;
      const apart = before && /^\p{Lu}/u.test(words) && !/[.!?:;,]$/.test(before) ? ". " : " ";
      if (last) last.description = before ? before + apart + words : words;
    };
    const range = dates(text);
    const alone = range && !range.before && !range.after ? range.startDate : undefined;
    if (last && alone && !last.date) last.date = alone;
    else if (last && !last.url && web(text) && !text.replace(URL, "").trim()) last.url = web(text);
    else if (last && BULLET.test(line)) {
      more(text);
      bulleted = true;
    }
    // A sentence, or the rest of one, is what the last project says of itself.
    else if (last && (/^\p{Ll}/u.test(text) || (!bulleted && (text.length > 60 || /[.!]$/.test(text))))) more(text);
    else {
      projects.push(projectOf(text));
      bulleted = false;
    }
  }
  return projects.filter(({ name }) => name);
};
