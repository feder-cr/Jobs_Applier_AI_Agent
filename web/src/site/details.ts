// The details form apart from how it looks: what it holds, and what the server says is wrong with it.
import type { Details } from "@/contract/schema";

/** Where the person stands on working in a country, as people say it. */
export const PERMITS = [
  { key: "yes", words: "I may work there", authorized: true, needsSponsorship: false },
  { key: "later", words: "I may work there now, and need a visa later", authorized: true, needsSponsorship: true },
  { key: "no", words: "I need a visa to work there", authorized: false, needsSponsorship: true },
] as const;
export type Permit = (typeof PERMITS)[number]["key"];

export function permitOf({ authorized, needsSponsorship }: Omit<Details["workAuthorizations"][number], "country">) {
  if (!authorized) return "no";
  return needsSponsorship ? "later" : "yes";
}

/** `fields` in the server's refusal goes by path ("details.phone"). The form knows its fields by their last name. */
export function mistakesIn(extra: Record<string, unknown>): Record<string, string> {
  const fields = extra.fields;
  if (typeof fields !== "object" || fields === null) return {};
  return Object.fromEntries(
    Object.entries(fields)
      .filter((entry): entry is [string, string] => typeof entry[1] === "string")
      .map(([path, words]) => [path.replace(/^details\./, "").split(".")[0] ?? path, words]),
  );
}

const web = (typed: string) => {
  const text = typed.trim();
  if (text === "") return null;
  return /^https?:\/\//i.test(text) ? text : `https://${text}`;
};
const orNull = (typed: string) => typed.trim() || null;

/** What was typed, as it is kept: no blanks around it, links with their https. */
export function tidy(details: Details): Details {
  return {
    ...details,
    firstName: details.firstName.trim(),
    lastName: details.lastName.trim(),
    email: details.email.trim(),
    phone: details.phone.trim(),
    postalCode: details.postalCode.trim(),
    city: orNull(details.city ?? ""),
    state: orNull(details.state ?? ""),
    linkedin: web(details.linkedin ?? ""),
    github: web(details.github ?? ""),
    website: web(details.website ?? ""),
  };
}
