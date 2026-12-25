import type { Application } from "@/contract/schema";

/** The list beside what is open: as wide as the one of the jobs, with the same rule after it. */
export const LIST = "border-rule lg:w-[clamp(23rem,34vw,32rem)] lg:shrink-0 lg:border-r";

/** The edges of what is open. On a wide screen a sign stands in the space before the words, on a phone beside them. */
export const SIDES = "px-4 md:px-10";

/** Where an application is opened: its form while that waits to be read, and its story at any other time. */
export const pathOf = ({ applicationId, status }: Pick<Application, "applicationId" | "status">) =>
  `/applications/${applicationId}${status === "needs_review" ? "/review" : ""}`;
