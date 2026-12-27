// What an AI may change in a resume that it fits to a job: the words, the order and what is left out. Never a fact.
// It notices new names and numbers. It cannot notice every sentence that says too much in plain words, so the person
// still reads each change before it is used.
import type { ResumeDocument } from "@/contract/schema";
import { origins } from "./changes";
import { cleanText, eachText, texts } from "./document";
import { ALSO_WORDS, CLAIMS, opens, TOOLS } from "./names";
import { type Amount, amountsOf, isGerman, keyOf, shareFrom, stemsOf, type Word, wordsOf } from "./words";

export interface Problem {
  /** Where in the proposal: "work.0.highlights.2". */
  path: string;
  message: string;
}

/** Everything in `proposed` that `base` does not say. An empty list means that it can be shown to the person. */
export const checkTailored = (base: ResumeDocument, proposed: ResumeDocument): Problem[] => {
  const [old, now] = [plain(base), plain(proposed)];
  const all = factsOf(linesOf(old));
  return [
    ...checkBasics(old, now, all),
    ...checkSame("education", old.education, now.education),
    ...checkSame("certificates", old.certificates, now.certificates),
    ...checkSame("languages", old.languages, now.languages),
    ...checkWork(old, now, all),
    ...checkProjects(old, now, all),
    ...checkSkills(old, now, all),
  ];
};

/** Without the other ways that Unicode has to write a letter or a digit: "４０" is 40 and "½" is 1/2. */
const plain = (document: ResumeDocument): ResumeDocument =>
  eachText(document, (text) => cleanText(text).normalize("NFKC"));

// ---------------------------------------------------------------- what a resume says

interface Facts {
  text: string;
  /** All words in order with a space around each, to look for whole phrases. */
  phrase: string;
  words: Set<string>;
  /** The words written with a capital where a plain word has none. */
  names: Set<string>;
  amounts: Amount[];
  german: boolean;
}

interface Line {
  text: string;
  /** A sentence, whose first word has a capital whatever it means. A skill or an employer is none. */
  sentence: boolean;
}

const factsOf = (said: Line[]): Facts => {
  const lines = said.map(({ text }) => text);
  const text = lines.join("\n");
  const words = said.flatMap(({ text, sentence }) =>
    wordsOf(text).map((word) => ({ ...word, first: word.first && sentence })),
  );
  return {
    text,
    phrase: ` ${lines
      .map((line) => wordsOf(line).map(({ key }) => key))
      .join(" | ")
      .replaceAll(",", " ")} `,
    words: new Set(words.map(({ key }) => key)),
    names: new Set(words.filter((word) => hasCapital(word) && !word.first).map(({ key }) => key)),
    amounts: lines.flatMap(amountsOf),
    german: isGerman(text),
  };
};

/** What a resume says in words. Of a date only the year counts: the 08 of 2021-08 is not "8 years". */
const linesOf = (part: unknown): Line[] =>
  texts(part)
    .filter(([path]) => !/^basics\.(email|phone|url|profiles)/.test(path))
    .map(([path, text]) => ({
      text: /(^|\.)(startDate|endDate|date)$/.test(path) ? text.slice(0, 4) : text,
      sentence: /(^|\.)(summary|highlights\.\d+|description)$/.test(path),
    }));

const hasCapital = ({ text }: Word) => /^\.?\p{Lu}/u.test(text);

/** Written as only names are: "C++", "S3", "GitHub", "AWS", "Node.js". Not "24h" or "10k", which are numbers. Digits of
 *  other scripts count too, because no number is read from them. */
const isTechnical = ({ text }: Word) =>
  !/^\d+(\.\d+)?(\p{Ll}*|[KMB])$/u.test(text) &&
  /\p{L}[+#]|\p{L}.*\d|\d.*\p{L}|\p{Ll}\p{Lu}|\p{Lu}{2}|\p{L}{2}\.\p{L}|\p{L}\.\p{L}{2}|^\.\p{L}|[^\P{N}\d]/u.test(
    text,
  );

// ---------------------------------------------------------------- the checks

/** The names, numbers and claims in a new text that the facts do not have. Names may come from the whole resume. */
const checkText = (path: string, text: string, facts: Facts, all: Facts, where: string): Problem[] => {
  const words = wordsOf(text);
  const missing = new Map<string, string>();
  const refuse = (what: string, message: string) => missing.set(what.toLowerCase(), message);

  for (const word of words) {
    const { key, first } = word;
    const name = hasCapital(word) && key !== "i";
    const said = [key, `${key}s`, key.replace(/s$/, "")].some((form) => all.words.has(form));
    if (said && !(name && !first && ALSO_WORDS.has(key) && !all.names.has(key))) continue;
    if (isTechnical(word) || (name && !first && (!all.german || ALSO_WORDS.has(key))))
      refuse(word.text, `“${word.text}” is not in your resume.`);
    else if (name && first && !all.german && !opens(key))
      refuse(word.text, `“${word.text}” is not in your resume. Begin with another word.`);
  }
  const keys = words.map(({ key }) => key);
  const phrase = ` ${keys.join(" ")} `;
  for (const tool of TOOLS) {
    if (!phrase.includes(` ${tool} `) || all.phrase.includes(` ${tool} `)) continue;
    const size = tool.split(" ").length;
    const at = keys.findIndex((_, start) => keys.slice(start, start + size).join(" ") === tool);
    const name = words.slice(at, at + size).map((word) => word.text);
    refuse(name.join(" "), `“${name.join(" ")}” is not in your resume.`);
  }
  for (const { text: number, value, bound } of amountsOf(text)) {
    // "50+" may become "50", never the other way round.
    const said = facts.amounts.some(
      (fact) => fact.value === value && (fact.bound === bound || (fact.bound === 1 && !bound)),
    );
    if (!said) refuse(number, `“${number}” is not in ${where}. Keep every number as you wrote it.`);
  }
  for (const claim of CLAIMS) {
    const [found] = claim.exec(text) ?? [];
    if (found && !claim.test(facts.text)) refuse(found, `“${found}” says more than ${where} does.`);
  }
  return [...missing.values()].map((message) => ({ path, message }));
};

const LISTS = {
  work: "jobs",
  education: "schools",
  certificates: "certificates",
  languages: "languages",
  "basics.profiles": "links",
};

/** Facts stay as they are, entry by entry. An empty text and none at all are the same. */
const checkSame = (path: keyof typeof LISTS, before: object[], after: object[]): Problem[] => {
  if (before.length !== after.length)
    return [
      {
        path,
        message: `Keep all ${LISTS[path]} of your resume, in the same order, and add none. It has ${before.length}.`,
      },
    ];
  return before.flatMap((entry, at) => checkFields(`${path}.${at}`, entry, after[at] ?? {}));
};

const checkFields = (path: string, before: object, after: object): Problem[] =>
  Object.entries(before).flatMap(([key, value]) => {
    const proposed = (after as Record<string, unknown>)[key];
    if ((value || null) === (proposed || null)) return [];
    const message = value ? `This has to stay “${value}”.` : "Your resume says nothing here. Leave it empty.";
    return [{ path: `${path}.${key}`, message }];
  });

const checkBasics = ({ basics: old, work }: ResumeDocument, { basics: now }: ResumeDocument, all: Facts): Problem[] => {
  const { label, summary, location, profiles, ...contact } = old;
  const problems = [
    ...checkFields("basics", contact, now),
    ...checkFields("basics.location", location, now.location),
    ...checkSame("basics.profiles", profiles, now.profiles),
  ];
  if (now.label && ![label, ...work.map(({ position }) => position)].includes(now.label))
    problems.push({ path: "basics.label", message: "Use the headline of your resume or one of your job titles." });
  if (now.summary && now.summary !== summary) {
    const path = "basics.summary";
    if (shareFrom(stemsOf(now.summary), stemsOf(all.text)) < 0.5)
      problems.push({ path, message: "Most of this summary is not in your resume. Use what the resume says." });
    problems.push(...checkText(path, now.summary, all, all, "your resume"));
  }
  return problems;
};

const checkWork = ({ work: old }: ResumeDocument, { work: now }: ResumeDocument, all: Facts): Problem[] => {
  const bare = (jobs: ResumeDocument["work"]) => jobs.map(({ highlights: _, ...job }) => job);
  const problems = checkSame("work", bare(old), bare(now));
  if (old.length !== now.length) return problems; // it is not known which job is which
  return [
    ...problems,
    ...old.flatMap((job, at) => {
      const highlights = now[at]?.highlights ?? [];
      const facts = factsOf(linesOf(job));
      const from = origins(job.highlights, highlights);
      return highlights.flatMap((text, line) => {
        const path = `work.${at}.highlights.${line}`;
        if (job.highlights.includes(text) && from[line] !== null) return [];
        const problems = checkText(path, text, facts, all, "what you wrote about this job");
        if (from[line] === null)
          problems.unshift({
            path,
            message: "This does not come from a line of this job. Rephrase one of its lines, each at most once.",
          });
        return problems;
      });
    }),
  ];
};

const checkProjects = ({ projects: old }: ResumeDocument, { projects: now }: ResumeDocument, all: Facts): Problem[] => {
  const left = [...old];
  return now.flatMap((project, at) => {
    const path = `projects.${at}`;
    const found = left.findIndex(({ name }) => name === project.name);
    const [source] = found < 0 ? [] : left.splice(found, 1);
    if (!source) return [{ path, message: `“${project.name}” is not one of your projects.` }];
    const { description, ...facts } = source;
    const problems = checkFields(path, facts, project);
    if (!project.description || project.description === description) return problems;
    if (origins([description], [project.description])[0] === null)
      problems.push({
        path: `${path}.description`,
        message: "This does not come from what you wrote about this project. Rephrase that.",
      });
    const said = factsOf(linesOf(source));
    return [
      ...problems,
      ...checkText(`${path}.description`, project.description, said, all, "what you wrote about it"),
    ];
  });
};

const checkSkills = ({ skills: old }: ResumeDocument, { skills: now }: ResumeDocument, all: Facts): Problem[] => {
  const groups = new Set(old.map(({ name }) => keyOf(name)));
  const listed = new Set(old.flatMap(({ name, keywords }) => [name, ...keywords].map(keyOf)));
  // Also one that the resume only mentions in a sentence. "Go" needs more than "go" there.
  const mentioned = (words: Word[]) =>
    words.length > 0 &&
    all.phrase.includes(` ${words.map(({ key }) => key).join(" ")} `) &&
    words.every(({ key }) => !ALSO_WORDS.has(key) || all.names.has(key));
  return now.flatMap(({ name, keywords }, at) => [
    ...(groups.has(keyOf(name))
      ? []
      : [{ path: `skills.${at}.name`, message: `“${name}” is not one of the groups of skills in your resume.` }]),
    ...keywords.flatMap((keyword, place) =>
      listed.has(keyOf(keyword)) || mentioned(wordsOf(keyword))
        ? []
        : [{ path: `skills.${at}.keywords.${place}`, message: `“${keyword}” is not in your resume.` }],
    ),
  ]);
};
