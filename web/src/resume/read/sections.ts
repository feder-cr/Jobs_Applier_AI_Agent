// A resume's sections by their headings, which may be decorated, spaced out, numbered or in another language.
// Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).
import { TITLE } from "./basics";
import { dates } from "./dates";

export type SectionKey =
  | "summary"
  | "work"
  | "education"
  | "skills"
  | "projects"
  | "languages"
  | "certificates"
  /** Awards, interests, references and the like, which our documents have no place for. */
  | "other";

/** Sections that hold lists, not a resume's core. */
const EXTRA: SectionKey[] = ["languages", "certificates", "other"];

const HEADINGS: [SectionKey, RegExp][] = [
  [
    "summary",
    /^((professional|career|personal) )?(summary|profile|objective)$|^(about( me)?|personal statement|profile summary|summary of qualifications)$|^(perfil( profesional| profissional)?|profil|kurzprofil|zusammenfassung|sobre m[ií]m?|à propos)$/i,
  ],
  [
    "work",
    /^((work|professional|relevant|relevant work|career) )?(experiences?|employment( history)?|work history|career( history)?|internships?)$|^professional background$|^((berufs)?erfahrung|(beruflicher )?werdegang|experiencia( laboral| profesional)?|exp[ée]riences?( professionnelles?)?|experi[êe]ncia( profissional)?|esperienza( lavorativa| professionale)?|werkervaring|경력|職歴|経歴|工作经历|工作经验)$/i,
  ],
  [
    "education",
    /^(education( history)?|(academic|educational) (background|qualifications?)|academics|qualifications|education and training)$|^(ausbildung|bildung|studium|educaci[óo]n|formaci[óo]n( acad[ée]mica)?|formation|[ée]ducation|forma[çc][ãa]o|educa[çc][ãa]o|istruzione|formazione|opleiding|학력|学歴|教育背景|教育经历)$/i,
  ],
  [
    "skills",
    /^((technical|key|core|professional) )?(skills|competencies|expertise|technologies|skill ?set|proficiencies)$|^(kenntnisse|f[äa]higkeiten|kompetenzen|competencias|habilidades|comp[ée]tences|compet[êe]ncias|competenze|vaardigheden|기술|スキル|技能)$/i,
  ],
  ["projects", /^((selected|personal|side) )?projects$|^(projekte|proyectos|projets|projetos|progetti|projecten)$/i],
  [
    "languages",
    /^(languages|language skills|language proficiency|sprachen|sprachkenntnisse|idiomas|langues|lingue|talen|언어|言語|语言)$/i,
  ],
  [
    "certificates",
    /^(certifications?|certificates|licen[cs]es)$|^(zertifikate|zertifizierungen|certificados|certificaciones|certificats|certificazioni|certificaten)$/i,
  ],
  [
    "other",
    /^(awards|achievements|honou?rs|volunteer( experience|ing|work)?|interests|hobbies|publications|references|referees|activities|courses|training|extracurricular activities)$|^(interessen|hobbys|ehrenamt|referenzen|auszeichnungen|publikationen|weiterbildung(en)?)$/i,
  ],
];

const match = (text: string) => HEADINGS.find(([, re]) => re.test(text))?.[0];

/**
 * Letter-spaced text, even where the PDF's kerning glued a pair back
 * together: "E X P E R I E N C E", "E D U C AT I O N", "SU M M A RY".
 */
const spaced = (text: string) => {
  const words = text.split(" ");
  const single = words.filter((w) => w.length === 1).length;
  return words.length >= 4 && words.every((w) => w.length <= 3) && single * 2 > words.length;
};

/** "C H A R T N O T E · S U M M A R Y": a letter-spaced line's parts. */
const PARTS = /\s+[·•|—–:]\s+/;

/**
 * A line that is a section heading, and which section: decorated ("— SKILLS
 * —", "■ Education:"), letter-spaced ("E X P E R I E N C E") or two in one
 * ("Skills & Tools", "Education and Certifications": the first names it,
 * unless it is one of the other sections).
 */
export const headingOf = (line: string): SectionKey | undefined => {
  // A list item ("• Languages", "- Skills") is content, even as one word.
  if (/^[•▪◦·*–-]\s/.test(line) && !/[*–—=_#-]$/.test(line)) return undefined;
  // "03 / Skills", "2. Experience", "§01 Education", "0 2 E D U C A T I O N":
  // the section's number isn't its name. Not "10 Experience" or "3 Awards",
  // lines in a list.
  const unnumbered = line.replace(/^\s*§?\s*(\d{1,2}\s*[/.):–—-]|0 ?\d(?=\s))\s*/, "");
  const plain = unnumbered
    .replace(/[^\p{L}\p{N}\s&/]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
  const pieces = unnumbered.split(PARTS);
  if (pieces.length > 1 && spaced(plain)) {
    // A styled line names its section last: "Clinical history · Experience".
    return pieces
      .map(headingOf)
      .filter((k) => k !== undefined)
      .pop();
  }
  const text = /^(\S ){3,}\S$/u.test(plain) || spaced(plain) ? plain.replace(/ /g, "") : plain;
  if (text.length === 0 || text.length > 40) return undefined;
  // "STUDY", "TOOLKIT": headings only in capitals; "Study" is a project.
  if (/^STUD(Y|IES)$/.test(text)) return "education";
  if (text === "TOOLKIT") return "skills";
  const whole = match(text);
  if (whole || TITLE.test(text)) return whole;
  // Capitals the PDF split apart: "ED UCATION", "E XPE RI E NCE".
  if (/^[\p{Lu} ]+$/u.test(text) && text.split(" ").length <= 8) {
    // A qualifier keeps its space: "WO R K EX PE R IE NCE" → "WORK EXPERIENCE".
    const joined = text
      .replace(/ /g, "")
      .replace(/^(WORK|PROFESSIONAL|RELEVANT|CAREER|TECHNICAL|KEY|CORE)(?=\p{Lu})/u, "$1 ");
    const found = match(joined);
    if (found) return found;
  }
  // Not "Training & Development" or "Languages & Frameworks": lines in a
  // list. "Honors & Awards", "Licenses and Certifications": both name one.
  const parts = text.split(/\s*(?:&|\/|\band\b)\s*/i).map(match);
  const first = parts[0];
  if (first === undefined || !EXTRA.includes(first)) return first;
  // "Training & Education": every part a section, the main one names it.
  if (parts.every((p) => p !== undefined)) return parts.find((p) => p !== undefined && !EXTRA.includes(p)) ?? first;
  return undefined;
};

/** Where a bare "Work" can start the jobs: not inside projects or volunteering. */
const BEFORE_JOBS = new Set<string>(["top", "summary", "skills"]);

/**
 * "Work" alone is also a word in a summary, a project or a skills group:
 * a heading only when nothing else heads the jobs, it comes after the
 * header, summary or skills, isn't "Selected Work" split over two lines,
 * and two or more date ranges follow it before the next heading, the first
 * within three lines.
 */
const bareWork = (lines: string[]) => {
  if (lines.some((line) => headingOf(line) === "work")) return () => false;
  return (i: number, at: string) => {
    if (!/^work$/i.test(lines[i] ?? "") || !BEFORE_JOBS.has(at)) return false;
    if (/\b(selected|recent|featured|client|creative)$/i.test(lines[i - 1] ?? "")) return false;
    const rest = lines.slice(i + 1);
    const end = rest.findIndex((line) => headingOf(line));
    const under = end < 0 ? rest : rest.slice(0, end);
    return under.slice(0, 3).some((line) => dates(line)) && under.filter((line) => dates(line)).length >= 2;
  };
};

/** The text's lines under each heading; `top` is everything before the first. */
export const sectionsOf = (lines: string[]) => {
  const work = bareWork(lines);
  const out: Record<SectionKey | "top", string[]> = {
    top: [],
    summary: [],
    work: [],
    education: [],
    skills: [],
    projects: [],
    languages: [],
    certificates: [],
    other: [],
  };
  let at: SectionKey | "top" = "top";
  for (const [i, line] of lines.entries()) {
    const heading: SectionKey | undefined = work(i, at) ? "work" : headingOf(line);
    if (heading) at = heading;
    else out[at].push(line);
  }
  return out;
};
