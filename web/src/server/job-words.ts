// A job of the API's jobs database as the person reads it.
import type { Job } from "../contract/schema";
import { logoPath } from "./logos";
import { countryName } from "./places";
import { cleanLine, webLink } from "./text";
import type { CatalogEmploymentType, CatalogJob, CatalogJobDetail } from "./tsenta/client";

const WORKPLACES = { REMOTE: "remote", HYBRID: "hybrid", ONSITE: "onsite" } as const;
const EMPLOYMENT: Record<CatalogEmploymentType, string> = {
  FULL_TIME: "Full-time",
  PART_TIME: "Part-time",
  CONTRACT: "Contract",
};
const PERIODS: Record<string, string> = {
  hourly: " an hour",
  weekly: " a week",
  monthly: " a month",
  yearly: " a year",
};

export function jobOf(job: CatalogJob | CatalogJobDetail): Omit<Job, "application" | "score"> {
  return {
    listingId: job.listingId,
    title: cleanLine(job.title),
    company: cleanLine(job.companyName),
    logo: logoPath(job.companyDomain),
    locations: [...new Set(job.locations.map((place) => placeOf(place, job.countries)))].filter(Boolean),
    workplace: WORKPLACES[job.workplaceType] ?? null,
    employment: (job.employmentType && EMPLOYMENT[job.employmentType]) || null,
    salary: salaryOf(job),
    postedAt: job.postedAt,
    url: webLink(job.url) ?? "",
  };
}

/** "Muscat, Muscat, Oman" and "Weston, , Kent" as someone would write them, and "Worthing, GB-WSX, GBR" without codes. */
export function placeOf(place: string, countries: string[]): string {
  const parts = cleanLine(place)
    .split(",")
    .map((part) => part.trim())
    .filter((part, at, all) => part && part.toLowerCase() !== all[at - 1]?.toLowerCase());
  const last = parts.at(-1) ?? "";
  // Two letters at the end of "Los Angeles, CA" are a state. After a state, or alone, they are a country.
  const isCode = last.length === 3 ? /^[A-Z]{3}$/.test(last) : /^[A-Z]{2}$/.test(last) && parts.length !== 2;
  const country = isCode ? countries.find((one) => last.startsWith(one)) : undefined;
  const name = country && countryName(country);
  if (!name) return parts.join(", ");
  const region = new RegExp(`^${country}-[A-Z\\d]{1,3}$`);
  return [...parts.slice(0, -1).filter((part) => !region.test(part)), name].join(", ");
}

type Pay = Pick<CatalogJob, "salaryMin" | "salaryMax" | "salaryCurrency" | "salaryPeriod">;

/** "$120k to $150k a year" */
export function salaryOf({ salaryMin, salaryMax, salaryCurrency, salaryPeriod }: Pay): string | null {
  const from = salaryMin ? money(salaryMin, salaryCurrency) : null;
  const to = salaryMax ? money(salaryMax, salaryCurrency) : null;
  const range =
    from && to && from !== to ? `${from} to ${to}` : from && to ? from : from ? `From ${from}` : to && `Up to ${to}`;
  return range ? range + (PERIODS[salaryPeriod ?? ""] ?? "") : null;
}

function money(amount: number, currency: string | null): string {
  const thousands = amount >= 10_000;
  const digits = new Intl.NumberFormat("en-US", {
    ...(/^[A-Z]{3}$/.test(currency ?? "") && { style: "currency", currency: currency ?? "" }),
    minimumFractionDigits: 0,
    maximumFractionDigits: thousands ? 1 : 2,
  });
  return thousands ? `${digits.format(amount / 1000)}k` : digits.format(amount);
}
