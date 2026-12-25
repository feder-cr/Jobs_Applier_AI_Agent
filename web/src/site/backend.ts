import type { PublicApi } from "@/contract/api";

/** Invented people and jobs in memory, to work on the pages without a database. Never part of a build. */
export const isFake = () => process.env.NODE_ENV !== "production" && process.env.AIHAWK_FAKE === "1";

/** The one door from the pages to the server behind them, in process. */
export async function backend(): Promise<PublicApi> {
  if (isFake()) {
    const { fakeBackend } = await import("./fake");
    return fakeBackend();
  }
  return (await import("@/server/api")).publicApi;
}
