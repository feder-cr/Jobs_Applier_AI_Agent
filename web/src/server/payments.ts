// The one place that talks to the payment company, Dodo Payments: its hosted checkout, its payments and its webhooks.
// One product is sold there, with the price left open ("pay what you want"): the checkout names it, and the buyer
// cannot change it. Six cents times a quantity would not do, because a buyer can change the quantity of any product.
// https://docs.dodopayments.com/api-reference/introduction.md
import { createHmac } from "node:crypto";
import { z } from "zod";
import { sameSecret } from "./crypto";
import { env } from "./env";

interface Order {
  purchaseId: string;
  email: string;
  amountCents: number;
}

export async function openCheckout({ purchaseId, email, amountCents }: Order) {
  const { PAYMENTS_PRODUCT_ID, SITE_URL } = env();
  const opened = z.object({ session_id: z.string(), checkout_url: z.url() });
  const checkout = await ask(opened, "/checkouts", {
    product_cart: [{ product_id: PAYMENTS_PRODUCT_ID, quantity: 1, amount: amountCents }],
    customer: { email },
    metadata: { purchase_id: purchaseId },
    return_url: new URL(`/packs/done?purchase=${purchaseId}`, SITE_URL).href,
    cancel_url: new URL("/packs", SITE_URL).href,
    session_expires_in_minutes: 60,
    // Dollars as on our pages, or a payment could not be held against the price of its pack.
    billing_currency: "USD",
    feature_flags: {
      allow_currency_selection: false,
      allow_discount_code: false,
      allow_phone_number_collection: false,
      redirect_immediately: true,
    },
  });
  return { checkoutId: checkout.session_id, url: checkout.checkout_url };
}

/** The payment that came of a checkout, or null while there is none that went through. */
export async function paidIn(checkoutId: string): Promise<string | null> {
  const read = z.object({ payment_id: z.string().nullish(), payment_status: z.string().nullish() });
  const checkout = await ask(read, `/checkouts/${encodeURIComponent(checkoutId)}`);
  return checkout.payment_status === "succeeded" ? (checkout.payment_id ?? null) : null;
}

/** Only what we look at. The rest is about the buyer and their card, and stays out of this server. */
const paymentSchema = z.object({
  payment_id: z.string(),
  status: z.string().nullish(),
  checkout_session_id: z.string().nullish(),
  metadata: z.object({ purchase_id: z.uuid().optional().catch(undefined) }),
  product_cart: z.array(z.object({ product_id: z.string(), quantity: z.number() })).nullish(),
  currency: z.string(),
  total_amount: z.number(), // with tax, in the smallest unit of the currency
  refund_status: z.string().nullish(),
  refunds: z.array(z.object({ status: z.string(), amount: z.number().nullish() })),
  disputes: z.array(z.object({ dispute_status: z.string() })),
});
export type Payment = z.infer<typeof paymentSchema>;

export function readPayment(paymentId: string): Promise<Payment> {
  return ask(paymentSchema, `/payments/${encodeURIComponent(paymentId)}`);
}

async function ask<T>(schema: z.ZodType<T>, path: string, body?: object): Promise<T> {
  const { PAYMENTS_API_URL, PAYMENTS_API_KEY } = env();
  const answer = await fetch(new URL(path, PAYMENTS_API_URL), {
    method: body ? "POST" : "GET",
    headers: { Authorization: `Bearer ${PAYMENTS_API_KEY}`, "Content-Type": "application/json" },
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(10_000),
  });
  const read = await answer.json().catch(() => null);
  if (answer.ok) return schema.parse(read);
  // Its status and its code go to the log. Its message can quote what we sent.
  throw Object.assign(new Error("The payment company refused."), { status: answer.status, code: read?.code });
}

/** Whether a webhook was signed with our secret, no more than five minutes ago. https://www.standardwebhooks.com */
export function isSigned(headers: Headers, body: Uint8Array): boolean {
  const secret = Buffer.from(env().PAYMENTS_WEBHOOK_SECRET?.replace(/^whsec_/, "") ?? "", "base64");
  const id = headers.get("webhook-id");
  const at = headers.get("webhook-timestamp");
  if (secret.length === 0 || !id || !at || !(Math.abs(Date.now() / 1000 - Number(at)) <= 300)) return false;
  const signature = createHmac("sha256", secret).update(`${id}.${at}.`).update(body).digest("base64");
  // Several while the secret is being changed for a new one.
  const sent = headers.get("webhook-signature")?.split(" ") ?? [];
  return sent.some((one) => sameSecret(one, `v1,${signature}`));
}
