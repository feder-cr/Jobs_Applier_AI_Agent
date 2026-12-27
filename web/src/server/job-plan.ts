// The API answers one particular search at a time. A person wants several titles in several places, of a level or two, so
// their wish becomes a list of searches, the most telling ones first.
import { EMPLOYMENTS, LEVELS, type Search, WORKPLACES } from "../contract/schema";
import { findPlace, type Where } from "./places";
import type { CatalogJob, CatalogJobsQuery } from "./tsenta/client";

export interface Wish extends Search {
  sort: "relevance" | "newest";
}

/** One search of the plan, and the words of its place when nobody here knows them. */
export interface Step {
  query: CatalogJobsQuery;
  unknownPlace: string | null;
}

type Named<Name extends keyof CatalogJobsQuery> = NonNullable<CatalogJobsQuery[Name]>;

const WAY: Record<Search["workplace"][number], Named<"workplaceType">> = {
  remote: "REMOTE",
  hybrid: "HYBRID",
  onsite: "ONSITE",
};
const LEVEL: Record<Search["level"][number], Named<"jobType">> = {
  mid: "MID_LEVEL",
  senior: "EXPERIENCED",
  entry: "ENTRY_LEVEL",
  internship: "INTERNSHIP",
};
const EMPLOYMENT: Record<Search["employment"][number], Named<"employmentType">> = {
  full_time: "FULL_TIME",
  part_time: "PART_TIME",
  contract: "CONTRACT",
};
const FIELD: Record<Search["field"][number], Named<"roleFamily">[]> = {
  software: ["SOFTWARE_ENGINEERING"],
  data: ["DATA_SCIENCE", "DATA"],
  product: ["PRODUCT_MANAGEMENT"],
  design: ["DESIGN"],
  it: ["IT_OPERATIONS"],
  engineering: [
    "MECHANICAL_ENGINEERING",
    "ELECTRICAL_ENGINEERING",
    "CIVIL_ENGINEERING",
    "INDUSTRIAL_ENGINEERING",
    "CHEMICAL_ENGINEERING",
  ],
  research: ["RESEARCH"],
  marketing: ["MARKETING"],
  sales: ["SALES"],
  operations: ["OPERATIONS", "BUSINESS_OPERATIONS"],
  people: ["HUMAN_RESOURCES", "PEOPLE_OPERATIONS"],
  finance: ["FINANCE"],
  consulting: ["CONSULTING"],
  legal: ["LEGAL"],
  healthcare: ["HEALTHCARE"],
  education: ["EDUCATION"],
};

/** The API needs one of these in every search. Without any, all levels are read one after the other. */
const NARROW = ["q", "city", "state", "companyName", "roleFamily", "jobType"] as const;
const ALL_LEVELS = Object.values(LEVEL).map((jobType) => ({ jobType }));
/** So many searches at most. What would make more of them is left to `fits`, which finds the same jobs, only slower. */
const MOST = 300;

export function planOf(wish: Wish): Step[] {
  const { postedWithinDays, sort } = wish;
  const everywhere: CatalogJobsQuery = {
    canApply: true,
    postedWithinDays,
    ...(wish.visa && { employerH1b: true }),
    ...(wish.noClearance && { excludeClearance: true, excludeCitizenOnly: true }),
  };
  // `order` is how far a search is from their first title in their first place, and so on. The nearest come first.
  let steps = placesOf(wish).map(({ place, unknown }, order) => {
    const query: CatalogJobsQuery = { ...place, ...everywhere };
    return { query, unknownPlace: unknown, order };
  });
  const each = (choices: CatalogJobsQuery[]) => {
    if (choices.length === 0 || (choices.length > 1 && steps.length * choices.length > MOST)) return;
    steps = steps.flatMap((step) =>
      choices.map((choice, at) => ({ ...step, query: { ...choice, ...step.query }, order: step.order + at })),
    );
  };
  each(wish.titles.map((q) => ({ q, sort })));
  each(payOf(wish));
  each(wish.company.map((companyName) => ({ companyName })));
  each(familiesOf(wish).map((roleFamily) => ({ roleFamily })));
  each(some(wish.level, LEVELS).map((level) => ({ jobType: LEVEL[level] })));
  each(some(wish.employment, EMPLOYMENTS).map((employment) => ({ employmentType: EMPLOYMENT[employment] })));
  const plan = new Map<string, (typeof steps)[number]>();
  for (const step of steps) {
    const narrow = NARROW.some((name) => step.query[name] !== undefined);
    for (const [at, level] of (narrow ? [{}] : ALL_LEVELS).entries()) {
      const query = { ...level, ...step.query };
      const key = JSON.stringify(query).toLowerCase();
      if (!plan.has(key)) plan.set(key, { ...step, query, order: step.order + at });
    }
  }
  return [...plan.values()].sort((a, b) => a.order - b.order);
}

/** Whether a job that was found is one they want. It knows what the API has no words for, and what the plan left out. */
export function fits(job: CatalogJob, wish: Wish): boolean {
  const families = familiesOf(wish);
  const levels = some(wish.level, LEVELS).map((one) => LEVEL[one]);
  const employments = some(wish.employment, EMPLOYMENTS).map((one) => EMPLOYMENT[one]);
  const company = job.companyName.toLowerCase();
  return (
    !names(job.title, wish.exclude) &&
    !names(job.companyName, wish.excludeCompany) &&
    (wish.company.length === 0 || wish.company.some((one) => company.includes(one.toLowerCase()))) &&
    (families.length === 0 || (job.roleFamily !== null && families.includes(job.roleFamily))) &&
    (levels.length === 0 || levels.includes(job.jobType)) &&
    (employments.length === 0 || (job.employmentType !== null && employments.includes(job.employmentType))) &&
    !(wish.visa && job.sponsorship === "NO_SPONSORSHIP")
  );
}

/** Whole words, so that "intern" does not leave out "Internal Auditor". */
function names(text: string, unwanted: string[]): boolean {
  const words = (one: string) =>
    ` ${one
      .toLowerCase()
      .replace(/[^\p{L}\p{N}+#]+/gu, " ")
      .trim()} `;
  return unwanted.some((one) => words(one).trim() !== "" && words(text).includes(words(one)));
}

/** All of them is the same as none: a job that does not say is wanted too. */
const some = <One>(chosen: One[], all: readonly One[]) => (chosen.length < all.length ? chosen : []);
const familiesOf = ({ field }: Wish) => field.flatMap((one) => FIELD[one]);

const HOURS_A_YEAR = 2080;
/** Where pay is often said by the hour. Elsewhere it is by the month. */
const HOURLY = new Set(["USD", "CAD", "GBP", "AUD"]);

/** The API compares pay of one currency and one period only, so what they want a year is asked for in two ways. */
function payOf({ payFrom, payCurrency: salaryCurrency }: Wish): CatalogJobsQuery[] {
  if (payFrom <= 0) return [];
  return [
    { salaryMin: payFrom, salaryCurrency, salaryPeriod: "yearly" },
    HOURLY.has(salaryCurrency)
      ? { salaryMin: Math.round((payFrom / HOURS_A_YEAR) * 100) / 100, salaryCurrency, salaryPeriod: "hourly" }
      : { salaryMin: Math.round(payFrom / 12), salaryCurrency, salaryPeriod: "monthly" },
  ];
}

/**
 * Where to look, and in which way of working. A remote job is wanted wherever in the country it is offered, so "remote"
 * looks in the countries of the places, and the other ways in the places themselves.
 */
function placesOf({ places, remote, workplace }: Wish): { place: Where; unknown: string | null }[] {
  const ways = some(workplace, WORKPLACES);
  const near: Where[] = ways.length === 0 ? [{}] : ways.filter((way) => way !== "remote").map(wayOf);
  const known = places.map((words) => {
    const { where, known } = findPlace(words);
    // What they ticked says more than a "remote" among the words of a place.
    const { workplaceType, ...place } = where;
    return { place: ways.length === 0 && workplaceType ? where : place, unknown: known ? null : words };
  });
  const all: { place: Where; unknown: string | null }[] = known.length > 0 ? known : [{ place: {}, unknown: null }];
  const found = all.flatMap(({ place, unknown }) => near.map((way) => ({ place: { ...place, ...way }, unknown })));
  // `remote` is what was asked before there were ways of working. It counts only without them.
  const beside = ways.length > 0 ? ways.includes("remote") : workplace.length > 0 ? places.length > 0 : remote;
  if (!beside) return found;
  // Without a place, "remote jobs too" can only mean remote jobs.
  if (places.length === 0 && ways.length === 0) found.pop();
  if (near.length === 0) {
    for (const { place, unknown } of known) if (unknown) found.push({ place: { ...place, ...REMOTE }, unknown });
  }
  for (const country of new Set(all.map(({ place }) => place.country))) {
    // Someone who named the whole country has its remote jobs already.
    const whole = found.some(
      ({ place }) => place.country === country && !place.workplaceType && Object.keys(place).length === 1,
    );
    if (!whole) found.push({ place: { ...(country && { country }), ...REMOTE }, unknown: null });
  }
  return found;
}

const wayOf = (way: Search["workplace"][number]): Where => ({ workplaceType: WAY[way] });
const REMOTE = wayOf("remote");
