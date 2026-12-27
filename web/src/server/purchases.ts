// Packs of applications. A purchase is written down here before its checkout opens. What came of it is always read at
// the payment company, whoever says that something happened: a webhook, or the person who waits for it.
import { z } from "zod";
import { ApiError } from "../contract/errors";
import type { Purchase, PurchaseInput, StartedPurchase } from "../contract/schema";
import { holdLeft } from "./balance";
import { db, transaction } from "./db";
import { env } from "./env";
import { inTurn } from "./in-turn";
import type { Person } from "./keys";
import { countAgainst, waitFor } from "./limits";
import { log, logFailure } from "./log";
import { PRICE_CENTS, packsOnSale } from "./offer";
import { isSigned, openCheckout, type Payment, paidIn, readPayment } from "./payments";

interface Row {
  id: string;
  person_id: string;
  applications: number;
  amount_cents: number;
  status: Purchase["status"];
  refunded: number;
  taken_back: number;
  checkout_id: string | null;
  payment_id: string | null;
  created_at: Date;
  paid_at: Date | null;
}

export async function startPurchase(person: Person, input: PurchaseInput): Promise<StartedPurchase> {
  if (!packsOnSale()) throw new ApiError(503, "packs_not_on_sale", "Packs are not on sale yet.");
  // Everyone shares what the payment company lets us ask in a minute, so one person cannot open checkouts without end.
  await countAgainst("checkout", person.id);
  const { rows } = await db().query<Row>(
    "INSERT INTO purchases (person_id, applications, amount_cents) VALUES ($1, $2, $3) RETURNING *",
    [person.id, input.applications, input.applications * PRICE_CENTS],
  );
  const row = rows[0] as Row;
  const order = { purchaseId: row.id, email: person.email, amountCents: row.amount_cents };
  const checkout = await openCheckout(order).catch((error) => {
    logFailure("checkout_did_not_open", error, { purchaseId: row.id });
    throw new ApiError(503, "unavailable", "The checkout does not open right now. Try again in a few minutes.");
  });
  await db().query("UPDATE purchases SET checkout_id = $2 WHERE id = $1", [row.id, checkout.checkoutId]);
  return { ...purchaseOf(row), checkoutUrl: checkout.url };
}

/** One that is still open is looked up at the payment company, so whoever waits for it needs no webhook. */
export async function readPurchase(person: Person, purchaseId: string): Promise<Purchase> {
  const row = await find(person, purchaseId);
  if (row.status !== "pending" || !row.checkout_id) return purchaseOf(row);
  if ((await waitFor("payment_read", person.id)) > 0) return purchaseOf(row);
  await lookAt(row.id, row.checkout_id);
  return purchaseOf(await find(person, purchaseId));
}

async function lookAt(purchaseId: string, checkoutId: string): Promise<void> {
  try {
    const paymentId = await paidIn(checkoutId);
    if (paymentId) await settle(paymentId);
  } catch (error) {
    logFailure("payment_not_read", error, { purchaseId });
  }
}

/**
 * For the schedule: someone who paid and closed the page has their pack even when no webhook comes. The first look is
 * after two minutes, and each next one when the purchase is five times as old, until it is older than a day.
 */
export async function settleOpen(): Promise<void> {
  const { rows } = await db().query<{ id: string; checkout_id: string }>(
    `WITH due AS (
       SELECT id FROM purchases WHERE status = 'pending' AND check_at <= now() AND checkout_id IS NOT NULL
       ORDER BY check_at LIMIT 10 FOR UPDATE SKIP LOCKED
     )
     UPDATE purchases SET check_at =
       CASE WHEN created_at > now() - interval '1 day' THEN now() + 4 * (now() - created_at) END
     FROM due WHERE purchases.id = due.id RETURNING purchases.id, checkout_id`,
  );
  await inTurn(rows, 5, ({ id, checkout_id }) => lookAt(id, checkout_id));
}

async function find(person: Person, purchaseId: string): Promise<Row> {
  // Compared as text, because what arrives in an address need not be a UUID.
  const { rows } = await db().query<Row>("SELECT * FROM purchases WHERE person_id = $1 AND id::text = $2", [
    person.id,
    purchaseId,
  ]);
  if (!rows[0]) throw new ApiError(404, "purchase_not_found", "This purchase is not in your list.");
  return rows[0];
}

export async function listPurchases(person: Person): Promise<Purchase[]> {
  const { rows } = await db().query<Row>("SELECT * FROM purchases WHERE person_id = $1 ORDER BY created_at DESC, id", [
    person.id,
  ]);
  return rows.map(purchaseOf);
}

function purchaseOf(row: Row): Purchase {
  return {
    purchaseId: row.id,
    status: row.status,
    applications: row.applications,
    takenBack: row.taken_back,
    amountCents: row.amount_cents,
    createdAt: row.created_at.toISOString(),
    paidAt: row.paid_at?.toISOString() ?? null,
  };
}

/** A payment names its purchase. A refund or a dispute names only its payment. */
const eventSchema = z.object({
  data: z.object({
    payment_id: z.string(),
    metadata: z.object({ purchase_id: z.uuid().optional().catch(undefined) }).nullish(),
  }),
});

/**
 * Something happened at the payment company. The account behind it may sell other things too, and those are events
 * like ours: what names none of our purchases is let go without a trace.
 */
export async function hear(headers: Headers, body: Uint8Array): Promise<void> {
  if (!isSigned(headers, body)) throw new ApiError(401, "wrong_signature", "This was not signed with our secret.");
  const { data: event } = eventSchema.safeParse(JSON.parse(Buffer.from(body).toString()));
  if (!event) return;
  const { payment_id, metadata } = event.data;
  const ours = await db().query("SELECT 1 FROM purchases WHERE payment_id = $1 OR id = $2", [
    payment_id,
    metadata?.purchase_id,
  ]);
  if (ours.rowCount) await settle(payment_id);
}

/** Writes down what the payment company says about a payment now. However often it is called, a pack counts once. */
export async function settle(paymentId: string): Promise<void> {
  const { rows: clock } = await db().query<{ now: string }>("SELECT clock_timestamp()::text AS now");
  const askedAt = clock[0]?.now;
  // Before the transaction: a payment company that is slow to answer must not keep a connection from everyone else.
  const payment = await readPayment(paymentId);
  if (payment.status !== "succeeded") return;
  const { purchase_id } = payment.metadata;
  await transaction(async (on) => {
    const { rows: owner } = await on.query<Pick<Row, "person_id">>("SELECT person_id FROM purchases WHERE id = $1", [
      purchase_id,
    ]);
    if (!owner[0]) return;
    const { paid } = await holdLeft(owner[0].person_id, on);
    // An answer from before a refund is not written over the one from after it.
    const { rows } = await on.query<Row>(
      "SELECT * FROM purchases WHERE id = $1 AND (read_at IS NULL OR read_at <= $2)",
      [purchase_id, askedAt],
    );
    const row = rows[0];
    if (!row) return;
    if (!row.payment_id) {
      // The page of the checkout lets the buyer ask for a pack twice. Then two are paid for.
      const packs = payment.product_cart?.[0]?.quantity || 1;
      row.applications *= packs;
      row.amount_cents *= packs;
    }
    if (!isFor(row, payment)) return log("payment_does_not_fit", { purchaseId: row.id, paymentId });
    const unused = row.payment_id ? paid : paid + row.applications;
    const refunded = refundedOf(row, payment);
    // Only what is new since the last time. What was used by then stays used, whatever they have bought since.
    const more = refunded - row.refunded;
    const takenBack = more > 0 ? row.taken_back + Math.min(more, unused) : Math.min(row.taken_back, refunded);
    await on.query(
      `UPDATE purchases SET status = $2, refunded = $3, taken_back = $4, payment_id = $5, applications = $6,
         amount_cents = $7, read_at = $8, paid_at = coalesce(paid_at, now()),
         refunded_at = CASE WHEN $3 > refunded THEN clock_timestamp() ELSE refunded_at END
       WHERE id = $1`,
      [
        row.id,
        refunded > 0 ? "refunded" : "paid",
        refunded,
        takenBack,
        paymentId,
        row.applications,
        row.amount_cents,
        askedAt,
      ],
    );
  });
}

/** Whether this pack was paid with it: in the checkout we opened for it, for our product, at the whole price. */
function isFor(row: Row, payment: Payment): boolean {
  if (row.payment_id) return row.payment_id === payment.payment_id;
  const products = payment.product_cart ?? [];
  return (
    // No id: the answer with it never came.
    (!row.checkout_id || row.checkout_id === payment.checkout_session_id) &&
    products.length === 1 &&
    products[0]?.product_id === env().PAYMENTS_PRODUCT_ID &&
    payment.currency === "USD" &&
    payment.total_amount >= row.amount_cents
  );
}

/** How many applications of a pack the money that went back had paid for. */
function refundedOf({ applications }: Row, payment: Payment): number {
  const over = ["dispute_won", "dispute_cancelled"];
  if (payment.refund_status === "full") return applications;
  if (payment.disputes.some(({ dispute_status }) => !over.includes(dispute_status))) return applications;
  const cents = payment.refunds
    .filter(({ status }) => status === "succeeded")
    .reduce((sum, { amount }) => sum + (amount ?? 0), 0);
  return Math.min(applications, Math.ceil((applications * cents) / payment.total_amount));
}
