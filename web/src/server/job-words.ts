// A job of the API's jobs database as the person reads it.
import type { Job } from "../contract/schema";
import { LOGOS } from "../site/headers";
import { env } from "./env";
import { countryName, countryOfCode, isStateCode } from "./places";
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
    logo: logoOf(job.companyDomain),
    locations: [...new Set(job.locations.map((place) => placeOf(place, job.countries)))].filter(Boolean),
    workplace: WORKPLACES[job.workplaceType] ?? null,
    employment: (job.employmentType && EMPLOYMENT[job.employmentType]) || null,
    salary: salaryOf(job),
    postedAt: job.postedAt,
    url: webLink(job.url) ?? "",
  };
}

/** Where the company's logo is, by its web address. A letter is drawn there for a company the service does not know. */
function logoOf(domain: string | null): string | null {
  const { LOGOS_CLIENT_ID: publicClientId } = env();
  if (!publicClientId || !domain) return null;
  return `${LOGOS}/?${new URLSearchParams({ publicClientId, domain, type: "icon", theme: "light" })}`;
}

/** "Muscat, Muscat, Oman" and "Weston, , Kent" as someone would write them, and "Worthing, GB-WSX, GBR" without codes. */
export function placeOf(place: string, countries: string[]): string {
  const parts = cleanLine(place)
    .split(",")
    .map((part) => part.trim())
    .filter(Boolean);
  const last = parts.at(-1) ?? "";
  // "CA" after a city is a state, and in a job of both countries nobody can tell California from Canada.
  const isState = isStateCode(last) && (parts.length === 2 || countries.includes("US"));
  const country = isState ? null : countryOfCode(last);
  const name = country && countries.includes(country) ? countryName(country) : null;
  const region = new RegExp(`^${country}-[A-Z\\d]{1,3}$`);
  const said = name ? [...parts.slice(0, -1).filter((part) => !region.test(part)), name] : parts;
  return said.filter((part, at) => part.toLowerCase() !== said[at - 1]?.toLowerCase()).join(", ");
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
