// A job of the API's jobs database as the person reads it.
import type { Job } from "../contract/schema";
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
    locations: job.locations.map(cleanLine).filter(Boolean),
    workplace: WORKPLACES[job.workplaceType] ?? null,
    employment: (job.employmentType && EMPLOYMENT[job.employmentType]) || null,
    salary: salaryOf(job),
    postedAt: job.postedAt,
    url: webLink(job.url) ?? "",
  };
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
