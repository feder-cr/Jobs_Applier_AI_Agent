// What AIHawk offers and what it costs. The numbers live here and nowhere else.
import type { Offer } from "../contract/schema";
import { PACK_SIZES } from "../contract/schema";
import { env } from "./env";

export const FREE_APPLICATIONS = 25;
export const PRICE_CENTS = 6;
export const PACKS = PACK_SIZES.map((applications) => ({ applications, amountCents: applications * PRICE_CENTS }));
/** The date of the terms people accept today. Stored with each person who does. */
export const TERMS_VERSION = "2026-12-24";

/** A site without a payment account works, and sells nothing. */
export function packsOnSale(): boolean {
  const { PAYMENTS_API_KEY, PAYMENTS_PRODUCT_ID, PAYMENTS_WEBHOOK_SECRET } = env();
  return Boolean(PAYMENTS_API_KEY && PAYMENTS_PRODUCT_ID && PAYMENTS_WEBHOOK_SECRET);
}

export function readOffer(): Offer {
  const { SITE_URL } = env();
  return {
    freeApplications: FREE_APPLICATIONS,
    priceCents: PRICE_CENTS,
    currency: "usd",
    packs: PACKS,
    packsOnSale: packsOnSale(),
    termsVersion: TERMS_VERSION,
    termsUrl: new URL("/terms", SITE_URL).href,
    privacyUrl: new URL("/privacy", SITE_URL).href,
  };
}
