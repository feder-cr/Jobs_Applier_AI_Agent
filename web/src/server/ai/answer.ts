// Answers to an employer's open questions, taken from the resume and the details and from nowhere else. What an AI may
// not answer for a person is decided here, by what the question says, and not left to the AI.
import { ApiError } from "../../contract/errors";
import type { Details, ReviewField } from "../../contract/schema";
import { readReview } from "../applications/review";
import { countriesIn, countryName } from "../places";
import { readProfile } from "../profile";
import { cleanLine } from "../text";
import { checkDrafts, keepDrafts, takesDraft } from "./drafts";
import { resumeOf } from "./score";
import type { Work } from "./work";

const MOST_OPTIONS = 300;
const LONGEST_QUOTE = 300;

/** Who someone is, and what they want to be paid. A form's own words for these come in a few languages. */
const NEVER = new RegExp(
  [
    "gender|\\bsex\\b|sexual|pronoun|transgender|lgbt|geschlecht|g[eé]nero|\\bgenre\\b|orientation|\\b(fe)?male\\b",
    "\\brace\\b|racial|ethnic|hispanic|latin[oax]|indigenous|aboriginal|na[ct]ionali[td]|staatsangeh|\\bcaste\\b|tribal",
    "religio|konfession|veteran|military|armed forces|disabilit|disabled|behinderung|handicap|discapacidad",
    "medical (condition|history)|\\bhealth\\b|pregnan|vaccin|\\bdrugs?\\b|allerg|illness|disease|smok(e|ing)|tobacco",
    "\\bage\\b|âge\\b|\\bedad\\b|\\balter\\b|how old|date of birth|birth ?da|geburt|naissance|nacimiento",
    "marital|married|familienstand|children|are you a parent|carer|caregiver|trade union|labou?r union|which generation|native language|mother tongue|criminal|convict|felon|misdemeanou?r|arrested|background check",
    "salary|compensation|\\bpay\\b|\\bwage|hourly rate|day rate|remuneration|gehalt|salaire|salario|\\bctc\\b|financial expectation|annual (figure|amount)|expected (income|earnings)",
    "self[- ]identif|equal (employment )?opportunity|\\beeo\\b|demographic|diversity",
  ].join("|"),
  "i",
);
/** Only the person's own word counts, which is in their details for each country they gave it for. */
const RIGHT_TO_WORK = new RegExp(
  "authori[sz]|visa|sponsor|work permit|right to (live|work)|(eligible|allowed|permitted|entitled) to (live|work)|legally|" +
    "citizen|immigration|green card|arbeitserlaubnis|aufenthalt|permis de travail|permiso de trabajo",
  "i",
);
/** A short list of choices can say what the question itself does not: "Please select", with "Male" and "Female". */
const SHORT_LIST = 12;

export const answering: Work<"draft_answers"> = {
  async input(person, { applicationId }) {
    const [{ application, fields }, resume, { details }] = await Promise.all([
      readReview(person, applicationId),
      resumeOf(person),
      readProfile(person),
    ]);
    const questions = askable(fields, details);
    if (questions.length === 0) {
      throw new ApiError(422, "nothing_to_answer", "The questions still open here are for you to answer.");
    }
    return {
      resume,
      details: inLines(details),
      job: { title: application.title, company: application.company },
      questions: questions.map(({ fieldId, section, label, kind, options }) => ({
        fieldId,
        section,
        question: label,
        kind,
        options,
      })),
    };
  },
  async save(person, { applicationId }, { answers }) {
    const [{ application, fields }, resume, { details }] = await Promise.all([
      readReview(person, applicationId),
      resumeOf(person),
      readProfile(person),
    ]);
    const questions = askable(fields, details);
    const said = { resume: [resume], details: inLines(details) };
    const drafts = answers.flatMap(({ fieldId, from, quote, value }) => {
      const question = questions.find((one) => one.fieldId === fieldId);
      const words = cleanLine(quote);
      const source = said[from].find((text) => contains(text, words));
      if (!question || source === undefined) return [];
      if (asksRightToWork(question)) {
        const right = details.workAuthorizations.find((one) => inWords(one) === source);
        if (!right || !countriesIn(question.label).has(right.country)) return [];
      }
      return [{ fieldId, value, basis: `Your ${from === "resume" ? "resume says" : "details say"}: “${words}”` }];
    });
    const { good } = checkDrafts(questions, drafts);
    if (good.length === 0) {
      throw new ApiError(
        422,
        "nothing_to_answer",
        "Your resume and your details do not answer the questions still open here.",
      );
    }
    await keepDrafts(person, application.applicationId, good);
  },
};

/** The open questions that an AI may answer for this person. */
export const askable = (fields: ReviewField[], { workAuthorizations }: Pick<Details, "workAuthorizations">) =>
  fields.filter((field) => {
    const { needsAnswer, value, label, options } = field;
    const open = needsAnswer || value === null || value === "" || (Array.isArray(value) && value.length === 0);
    if (!open || !takesDraft(field) || (options?.length ?? 0) > MOST_OPTIONS) return false;
    if (NEVER.test(allWords(field))) return false;
    return !asksRightToWork(field) || workAuthorizations.some(({ country }) => countriesIn(label).has(country));
  });

const asksRightToWork = (field: ReviewField) => RIGHT_TO_WORK.test(allWords(field));

function allWords({ section, label, options }: ReviewField): string {
  const choices = options && options.length <= SHORT_LIST ? options.map((option) => option.label) : [];
  return [section, label, ...choices].join("\n");
}

function inLines(details: Details): string[] {
  const { firstName, lastName, email, phone, city, state, postalCode, country, linkedin, github, website } = details;
  const said: [string, string | null][] = [
    ["Name", `${firstName} ${lastName}`.trim()],
    ["Email", email],
    ["Phone", phone],
    ["City", city],
    ["State or region", state],
    ["Postal code", postalCode],
    ["Country", countryName(country)],
    ["LinkedIn", linkedin],
    ["GitHub", github],
    ["Website", website],
  ];
  return [
    ...said.flatMap(([name, value]) => (value ? [`${name}: ${value}`] : [])),
    ...details.workAuthorizations.map(inWords),
  ];
}

function inWords({ country, authorized, needsSponsorship }: Details["workAuthorizations"][number]): string {
  const sponsorship = needsSponsorship ? "needs sponsorship there" : "needs no sponsorship there";
  return `Allowed to work in ${countryName(country) ?? country}: ${authorized ? "yes" : "no"}, ${sponsorship}`;
}

/** Whether these words are there, however the lines were broken and the quotes were drawn. */
function contains(text: string, words: string): boolean {
  const plain = (one: string) =>
    cleanLine(one.normalize("NFKC")).replace(/[‘’]/g, "'").replace(/[“”]/g, '"').toLowerCase();
  return words.length > 1 && words.length <= LONGEST_QUOTE && plain(text).includes(plain(words));
}
