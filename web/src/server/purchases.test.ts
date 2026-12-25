import { afterAll, afterEach, beforeAll, expect, spyOn, test } from "bun:test";
import { createHmac, randomBytes, randomUUID } from "node:crypto";
import { POST } from "../app/api/payments/route";
import { giveBack, holdLeft, readLeft } from "./balance";
import { db, transaction } from "./db";
import type { Person } from "./keys";
import { readOffer } from "./offer";
import { listPurchases, readPurchase, settle, settleOpen, startPurchase } from "./purchases";
import { signedInPerson, testServer } from "./testing";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
const logged = () => out.mock.calls.map(([line]) => String(line));
afterEach(() => void out.mockClear());

const SECRET = `whsec_${randomBytes(24).toString("base64")}`;
const PRODUCT = "pdt_packs";

type Order = { product_cart: { amount: number }[]; metadata: { purchase_id: string }; return_url: string };
type Paid = ReturnType<typeof payment>;

/** The payment company in memory, answering in the shapes of its docs. */
const company = {
  orders: new Map<string, Order>(),
  payments: new Map<string, Paid>(),
  asked: [] as string[],
  /** What happens to the next answer once its work is done. */
  next: null as null | "lost" | Promise<void>,
  /** While it is there, no answer comes before it is done. */
  hangs: null as null | Promise<void>,
};
let server: ReturnType<typeof Bun.serve>;

beforeAll(() => {
  server = Bun.serve({
    port: 0,
    async fetch(request) {
      const { pathname } = new URL(request.url);
      company.asked.push(`${request.method} ${pathname}`);
      if (request.headers.get("authorization") !== "Bearer dodo_test_key") return new Response(null, { status: 401 });
      const id = pathname.split("/")[2] ?? "";
      let answer: object | undefined;
      if (request.method === "POST") {
        const session = `cks_${randomUUID()}`;
        company.orders.set(session, (await request.json()) as Order);
        answer = { session_id: session, checkout_url: `https://checkout.example.com/session/${session}` };
      } else if (pathname.startsWith("/checkouts/") && company.orders.has(id)) {
        const paid = [...company.payments.values()].findLast((one) => one.checkout_session_id === id);
        answer = { id, payment_id: paid?.payment_id ?? null, payment_status: paid?.status ?? null };
      } else answer = company.payments.get(id);
      const body = JSON.stringify(answer ?? { code: "NOT_FOUND", message: "Not found" });
      const { next } = company;
      company.next = null;
      if (next === "lost") return new Response(null, { status: 502 });
      await next;
      await company.hangs;
      return new Response(body, { status: answer ? 200 : 404 });
    },
  });
  Object.assign(process.env, {
    PAYMENTS_API_URL: server.url.origin,
    PAYMENTS_API_KEY: "dodo_test_key",
    PAYMENTS_PRODUCT_ID: PRODUCT,
    PAYMENTS_WEBHOOK_SECRET: SECRET,
  });
});
afterAll(() => server.stop(true));

function payment(checkout: string, order: Order, changes: object = {}) {
  return {
    payment_id: `pay_${randomUUID()}`,
    status: "succeeded",
    checkout_session_id: checkout,
    metadata: order.metadata as { purchase_id?: string },
    product_cart: [{ product_id: PRODUCT, quantity: 1 }],
    currency: "USD",
    total_amount: order.product_cart[0]?.amount ?? 0,
    refund_status: null as string | null,
    refunds: [] as { status: string; amount: number }[],
    disputes: [] as { dispute_status: string }[],
    customer: { email: "buyer@example.com", name: "A Buyer" },
    ...changes,
  };
}

/** The buyer pays, and nobody tells us. */
function pay(purchaseId: string, changes: object = {}): Paid {
  const found = [...company.orders].find(([, order]) => order.metadata.purchase_id === purchaseId);
  if (!found) throw new Error("There is no such checkout.");
  const paid = payment(...found, changes);
  company.payments.set(paid.payment_id, paid);
  return paid;
}

/** A webhook, signed as the payment company signs it, and what our route answers. */
async function tell(type: string, data: object, { secret = SECRET, at = Date.now(), changed = "", more = "" } = {}) {
  const body = JSON.stringify({ business_id: "bus_1", type, timestamp: new Date().toISOString(), data });
  const id = `msg_${randomUUID()}`;
  const seconds = Math.floor(at / 1000);
  const key = Buffer.from(secret.slice("whsec_".length), "base64");
  const signature = createHmac("sha256", key).update(`${id}.${seconds}.${body}`).digest("base64");
  const headers = {
    "webhook-id": id,
    "webhook-timestamp": `${seconds}`,
    "webhook-signature": `${more}v1,${signature}`,
  };
  const request = new Request("https://aihawk.example.com/api/payments", {
    method: "POST",
    headers,
    body: body + changed,
  });
  return (await POST(request, { params: Promise.resolve({}) })).status;
}
const tellPaid = (paid: Paid) => tell("payment.succeeded", paid);
const tellOf = (type: string, paid: Paid) => tell(type, { payment_id: paid.payment_id, status: "succeeded" });

const buyer = async () => (await signedInPerson(`${randomUUID()}@example.com`)).person;
/** Someone with a pack that is paid for, of which `used` are gone after the 25 free ones. */
async function owner(applications: 100 | 250 | 1000 = 100, used = 0) {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications });
  const paid = pay(purchaseId);
  await tellPaid(paid);
  await use(person, used);
  return { person, purchaseId, paid };
}
const use = (person: Person, used: number) =>
  db().query("UPDATE people SET spent = $2 WHERE id = $1", [person.id, used > 0 ? 25 + used : 0]);
const bought = async (person: Person) => (await readLeft(person.id)).paid;

test("a pack is paid for at the checkout, at the price of our page", async () => {
  const person = await buyer();
  const started = await startPurchase(person, { applications: 250 });
  expect(started).toMatchObject({
    status: "pending",
    applications: 250,
    amountCents: 1500,
    takenBack: 0,
    paidAt: null,
  });
  const [session, order] = [...company.orders].at(-1) ?? [];
  expect(started.checkoutUrl).toBe(`https://checkout.example.com/session/${session}`);
  expect(order).toMatchObject({
    product_cart: [{ product_id: PRODUCT, quantity: 1, amount: 1500 }],
    customer: { email: person.email },
    metadata: { purchase_id: started.purchaseId },
    return_url: `https://aihawk.example.com/packs/done?purchase=${started.purchaseId}`,
    billing_currency: "USD",
  });
  expect(await bought(person)).toBe(0);
  expect(await readPurchase(person, started.purchaseId)).not.toHaveProperty("checkoutUrl");
});

test("a paid pack counts once, however many webhooks and pages come at the same time", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 250 });
  const paid = pay(purchaseId);
  const at = Array.from({ length: 6 });
  await Promise.all([...at.map(() => tellPaid(paid)), ...at.map(() => readPurchase(person, purchaseId))]);
  const after = await readPurchase(person, purchaseId);
  expect(after).toMatchObject({ status: "paid", takenBack: 0, paidAt: expect.any(String) });
  expect(await bought(person)).toBe(250);
  expect(await tellPaid(paid)).toBe(200);
  expect(await readPurchase(person, purchaseId)).toEqual(after);
  expect(await bought(person)).toBe(250);
});

test("the page after paying needs no webhook, and asks the payment company only now and then", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  company.asked = [];
  const reads = await Promise.all(Array.from({ length: 8 }, () => readPurchase(person, purchaseId)));
  expect(reads.every(({ status }) => status === "pending")).toBe(true);
  expect(company.asked).toHaveLength(1);
  pay(purchaseId);
  await db().query("DELETE FROM rate_limits"); // three seconds later
  expect((await readPurchase(person, purchaseId)).status).toBe("paid");
  company.asked = [];
  expect((await readPurchase(person, purchaseId)).status).toBe("paid");
  expect(company.asked).toEqual([]);
});

test("a payment company that is out of reach leaves the purchase as it was", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  const paid = pay(purchaseId);
  company.next = "lost";
  expect((await readPurchase(person, purchaseId)).status).toBe("pending");
  company.next = "lost";
  expect(await tellPaid(paid)).toBe(503); // so that it is told again
  expect(await tellPaid(paid)).toBe(200);
  expect(await bought(person)).toBe(100);
});

test("a webhook with a wrong or an old signature is refused", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  const paid = pay(purchaseId);
  const send = (how: Parameters<typeof tell>[2]) => tell("payment.succeeded", paid, how);
  const minutes = (count: number) => Date.now() + count * 60_000;
  expect(await send({ secret: `whsec_${randomBytes(24).toString("base64")}` })).toBe(401);
  expect(await send({ changed: " " })).toBe(401);
  expect(await send({ at: minutes(-6) })).toBe(401);
  expect(await send({ at: minutes(6) })).toBe(401);
  const bare = new Request("https://aihawk.example.com/api/payments", { method: "POST", body: JSON.stringify(paid) });
  expect((await POST(bare, { params: Promise.resolve({}) })).status).toBe(401);
  // Without a secret nothing is signed, not even with an empty one.
  delete process.env.PAYMENTS_WEBHOOK_SECRET;
  expect(await send({ secret: "whsec_" })).toBe(401);
  process.env.PAYMENTS_WEBHOOK_SECRET = SECRET;
  expect(await bought(person)).toBe(0);
  // While the secret is being changed, the signature of the old one comes along.
  expect(await send({ at: minutes(-4), more: "v1,b2xkIG9uZQ== " })).toBe(200);
  expect(await bought(person)).toBe(100);
});

test("a payment that is not for this pack changes nothing", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 250 });
  const other = await startPurchase(person, { applications: 100 });
  const wrong: Record<string, object> = {
    "another purchase": { metadata: { purchase_id: other.purchaseId } },
    "another checkout": { checkout_session_id: "cks_other" },
    "another product": { product_cart: [{ product_id: "pdt_other", quantity: 1 }] },
    "a second product": { product_cart: [PRODUCT, "pdt_other"].map((product_id) => ({ product_id, quantity: 1 })) },
    "no product": { product_cart: null },
    "a smaller amount": { total_amount: 1499 },
    "one price for two": { product_cart: [{ product_id: PRODUCT, quantity: 2 }] },
    "another currency": { currency: "INR", total_amount: 130_000 },
    "not paid yet": { status: "processing" },
    "not paid": { status: "failed" },
  };
  for (const [why, changes] of Object.entries(wrong)) {
    const paid = pay(purchaseId, changes);
    expect([why, await tellPaid(paid)]).toEqual([why, 200]);
    // Whoever wakes us can name any purchase. What counts is the one the payment names.
    await tell("payment.succeeded", { ...paid, metadata: { purchase_id: purchaseId } });
    expect([why, await bought(person)]).toEqual([why, 0]);
  }
  expect((await listPurchases(person)).map(({ status }) => status)).toEqual(["pending", "pending"]);
  expect(logged().some((line) => line.includes("payment_does_not_fit") && line.includes(purchaseId))).toBe(true);
  expect(logged().join()).not.toMatch(/buyer|1499|INR/i);
  await tellPaid(pay(purchaseId, { total_amount: 1785 })); // with tax on top
  expect(await bought(person)).toBe(250);
});

test("a buyer who asks for a pack twice at the checkout gets two", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  const paid = pay(purchaseId, { product_cart: [{ product_id: PRODUCT, quantity: 2 }], total_amount: 1200 });
  await Promise.all([tellPaid(paid), tellPaid(paid)]);
  await tellPaid(paid);
  expect(await readPurchase(person, purchaseId)).toMatchObject({ applications: 200, amountCents: 1200 });
  expect(await bought(person)).toBe(200);
});

test("what the same account sells besides packs is let go without a trace", async () => {
  await owner();
  const rows = async () => (await db().query("SELECT * FROM purchases ORDER BY id")).rows;
  const before = await rows();
  out.mockClear();
  company.asked = [];
  const theirs = payment("cks_theirs", { product_cart: [{ amount: 9900 }], metadata: {}, return_url: "" } as never, {
    product_cart: [{ product_id: "pdt_theirs", quantity: 1 }],
  });
  company.payments.set(theirs.payment_id, theirs);
  for (const metadata of [{}, { purchase_id: randomUUID() }, { purchase_id: "order 7" }, { plan: "gold" }]) {
    expect(await tell("payment.succeeded", { ...theirs, metadata })).toBe(200);
  }
  expect(await tellOf("refund.succeeded", theirs)).toBe(200);
  expect(await tell("subscription.active", { subscription_id: "sub_1", customer: theirs.customer })).toBe(200);
  expect(await tell("customer.created", theirs.customer)).toBe(200);
  expect(await rows()).toEqual(before);
  expect(logged()).toEqual([]);
  expect(company.asked).toEqual([]);
});

test("a refund takes back the part it paid for", async () => {
  const { person, purchaseId, paid } = await owner();
  Object.assign(paid, { total_amount: 720, refund_status: "partial", refunds: [{ status: "succeeded", amount: 360 }] });
  await tellOf("refund.succeeded", paid);
  expect(await readPurchase(person, purchaseId)).toMatchObject({ status: "refunded", takenBack: 50 });
  paid.refunds.push({ status: "failed", amount: 360 }, { status: "pending", amount: 100 });
  await tellOf("refund.failed", paid);
  await tellPaid(paid);
  expect(await bought(person)).toBe(50);
  Object.assign(paid, { refund_status: "full" });
  await tellOf("refund.succeeded", paid);
  expect(await readPurchase(person, purchaseId)).toMatchObject({
    status: "refunded",
    applications: 100,
    takenBack: 100,
  });
  expect(await bought(person)).toBe(0);
});

test("a refund takes back nothing that was used", async () => {
  const { person, purchaseId, paid } = await owner(100, 30);
  paid.refund_status = "full";
  await tellOf("refund.succeeded", paid);
  await tellOf("refund.succeeded", paid);
  expect((await readPurchase(person, purchaseId)).takenBack).toBe(70);
  expect(await bought(person)).toBe(0);

  const all = await owner(100, 100);
  all.paid.refund_status = "full";
  await tellOf("refund.succeeded", all.paid);
  expect(await readPurchase(all.person, all.purchaseId)).toMatchObject({ status: "refunded", takenBack: 0 });
  expect(await bought(all.person)).toBe(0);

  // Of two packs with 150 used, 50 are left to take back.
  const two = await owner(100);
  await tellPaid(pay((await startPurchase(two.person, { applications: 100 })).purchaseId));
  await use(two.person, 150);
  two.paid.refund_status = "full";
  await tellOf("refund.succeeded", two.paid);
  expect((await readPurchase(two.person, two.purchaseId)).takenBack).toBe(50);
  expect(await bought(two.person)).toBe(0);
});

/** So many applications of theirs that are on their way, as `use` counts them. */
const send = async (person: Person, count: number): Promise<string[]> => {
  const { rows } = await db().query<{ id: string }>(
    `INSERT INTO applications (person_id, request_id, job_key, review, request)
     SELECT $1, gen_random_uuid(), gen_random_uuid(), true, '' FROM generate_series(1, $2) RETURNING id`,
    [person.id, count],
  );
  await db().query("UPDATE people SET spent = spent + $2 WHERE id = $1", [person.id, count]);
  return rows.map(({ id }) => id);
};
/** They were not sent after all. */
const comeBack = async (person: Person, ids: string[]) => {
  for (const id of ids) {
    await transaction(async (on) => {
      await holdLeft(person.id, on);
      await giveBack(id, on);
    });
  }
};

test("what was on its way during a refund or a dispute is not theirs to spend when it comes back", async () => {
  for (const [event, change] of [
    ["refund.succeeded", { refund_status: "full" }],
    ["dispute.opened", { disputes: [{ dispute_status: "dispute_opened" }] }],
  ] as const) {
    const { person, purchaseId, paid } = await owner();
    const ids = await send(person, 35); // the 25 free ones and 10 of the pack
    Object.assign(paid, change);
    await tellOf(event, paid);
    expect(await readLeft(person.id)).toEqual({ free: 0, paid: 0, total: 0 });
    await comeBack(person, ids.slice(0, 23));
    expect(await readLeft(person.id)).toEqual({ free: 13, paid: 0, total: 13 });
    expect((await readPurchase(person, purchaseId)).takenBack).toBe(100);
    await comeBack(person, ids);
    expect(await readLeft(person.id)).toEqual({ free: 25, paid: 0, total: 25 });
  }
});

test("a dispute that is won gives back all it took, also what came back in the meantime", async () => {
  const { person, paid } = await owner();
  const ids = await send(person, 35);
  paid.disputes = [{ dispute_status: "dispute_opened" }];
  await tellOf("dispute.opened", paid);
  await comeBack(person, ids.slice(0, 4));
  paid.disputes = [{ dispute_status: "dispute_won" }];
  await tellOf("dispute.won", paid);
  expect(await readLeft(person.id)).toEqual({ free: 0, paid: 94, total: 94 });
});

test("a pack bought after a refund is not touched by it, whatever is told again or comes back", async () => {
  const { person, purchaseId, paid } = await owner();
  const [old] = await send(person, 125);
  paid.refund_status = "full";
  await tellOf("refund.succeeded", paid);
  expect((await readPurchase(person, purchaseId)).takenBack).toBe(0);
  await tellPaid(pay((await startPurchase(person, { applications: 100 })).purchaseId));
  expect(await bought(person)).toBe(100);
  await tellOf("refund.succeeded", paid);
  await tellPaid(paid);
  expect(await bought(person)).toBe(100);
  // One of the new pack that fails is theirs again. One from before the refund is not.
  const [fresh] = await send(person, 1);
  await comeBack(person, [fresh as string]);
  expect(await bought(person)).toBe(100);
  await comeBack(person, [old as string]);
  expect(await bought(person)).toBe(100);
  expect((await readPurchase(person, purchaseId)).takenBack).toBe(1);
});

test("a payment company that hangs holds up nobody else", async () => {
  const { person, paid } = await owner();
  let answer = () => {};
  company.asked = [];
  company.hangs = new Promise<void>((resolve) => (answer = resolve));
  const told = Array.from({ length: 8 }, () => tellPaid(paid));
  while (company.asked.length < 8) await Bun.sleep(1);
  const quick = await Promise.race([bought(person), Bun.sleep(2000)]);
  company.hangs = null;
  answer();
  expect(quick).toBe(100);
  expect(await Promise.all(told)).toEqual(Array(8).fill(200));
});

test("the schedule finds a payment nobody told us about, and gives up on a checkout nobody paid", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  const { purchaseId: left } = await startPurchase(person, { applications: 250 });
  pay(purchaseId);
  const age = (minutes: number) =>
    db().query(
      "UPDATE purchases SET created_at = now() - make_interval(mins => $2), check_at = now() WHERE person_id = $1",
      [person.id, minutes],
    );
  const wait = async () =>
    (await db().query("SELECT extract(epoch FROM check_at - now()) / 60 AS wait FROM purchases WHERE id = $1", [left]))
      .rows[0].wait as string | null;
  company.asked = [];
  await settleOpen(); // the checkout has only just opened
  expect(company.asked).toEqual([]);
  await age(2);
  await settleOpen();
  expect((await listPurchases(person)).map(({ status }) => status).sort()).toEqual(["paid", "pending"]);
  expect(await bought(person)).toBe(100);
  expect(Number(await wait())).toBeCloseTo(8, 0);
  await age(25 * 60);
  await settleOpen();
  expect(await wait()).toBeNull();
});

test("a dispute counts as a refund until it is won or cancelled", async () => {
  for (const [end, left] of [
    ["dispute_won", 70],
    ["dispute_cancelled", 70],
    ["dispute_lost", 0],
    ["dispute_expired", 0],
  ] as const) {
    const { person, purchaseId, paid } = await owner(100, 30);
    paid.disputes = [{ dispute_status: "dispute_opened" }];
    await tellOf("dispute.opened", paid);
    expect(await readPurchase(person, purchaseId)).toMatchObject({ status: "refunded", takenBack: 70 });
    expect(await bought(person)).toBe(0);
    paid.disputes = [{ dispute_status: end }];
    await tellOf(end.replace("_", "."), paid);
    expect([end, await bought(person)]).toEqual([end, left]);
    expect((await readPurchase(person, purchaseId)).status).toBe(left ? "paid" : "refunded");
  }
});

test("events may come in any order", async () => {
  const person = await buyer();
  const { purchaseId } = await startPurchase(person, { applications: 100 });
  const paid = pay(purchaseId, { refund_status: "full", refunds: [{ status: "succeeded", amount: 600 }] });
  await tellOf("refund.succeeded", paid);
  expect((await listPurchases(person))[0]?.status).toBe("pending");
  await tellPaid(paid);
  expect(await readPurchase(person, purchaseId)).toMatchObject({ status: "refunded", takenBack: 100 });
  await tell("payment.processing", { ...paid, status: "processing", refund_status: null });
  expect(await bought(person)).toBe(0);
});

test("an answer from before a refund is not written over the one from after it", async () => {
  const { person, paid } = await owner();
  let answer = () => {};
  company.next = new Promise<void>((resolve) => (answer = resolve));
  company.asked = [];
  const early = settle(paid.payment_id);
  while (company.asked.length === 0) await Bun.sleep(1);
  paid.refund_status = "full";
  const late = tellOf("refund.succeeded", paid);
  await Bun.sleep(50);
  answer();
  await Promise.all([early, late]);
  expect(await bought(person)).toBe(0);
});

test("a checkout whose answer was lost can be started again, and counts if it is paid after all", async () => {
  const person = await buyer();
  company.next = "lost";
  await expect(startPurchase(person, { applications: 100 })).rejects.toMatchObject({
    status: 503,
    message: "The checkout does not open right now. Try again in a few minutes.",
  });
  const lost = (await listPurchases(person))[0]?.purchaseId as string;
  company.asked = [];
  expect((await readPurchase(person, lost)).status).toBe("pending");
  expect(company.asked).toEqual([]);
  await tellPaid(pay((await startPurchase(person, { applications: 250 })).purchaseId));
  await tellPaid(pay(lost));
  expect(await bought(person)).toBe(350);
});

test("a purchase is shown to the one who made it and nobody else", async () => {
  const { person, purchaseId } = await owner();
  const later = await startPurchase(person, { applications: 1000 });
  expect((await listPurchases(person)).map((one) => one.purchaseId)).toEqual([later.purchaseId, purchaseId]);
  const other = await buyer();
  expect(await listPurchases(other)).toEqual([]);
  for (const id of [purchaseId, randomUUID(), "nope", "' OR true"]) {
    await expect(readPurchase(other, id)).rejects.toMatchObject({ status: 404, code: "purchase_not_found" });
  }
});

test("a site without a payment account sells nothing and says so", async () => {
  const person = await buyer();
  expect(readOffer().packsOnSale).toBe(true);
  for (const name of ["PAYMENTS_API_KEY", "PAYMENTS_PRODUCT_ID", "PAYMENTS_WEBHOOK_SECRET"]) {
    const value = process.env[name];
    delete process.env[name];
    expect(readOffer().packsOnSale).toBe(false);
    const buying = startPurchase(person, { applications: 100 });
    await expect(buying).rejects.toMatchObject({ status: 503, message: "Packs are not on sale yet." });
    process.env[name] = value;
  }
  expect(await listPurchases(person)).toEqual([]);
});

test("one person opens so many checkouts in an hour and no more", async () => {
  const person = await buyer();
  for (let time = 0; time < 20; time++) await startPurchase(person, { applications: 100 });
  const more = startPurchase(person, { applications: 100 });
  await expect(more).rejects.toMatchObject({ status: 429, code: "rate_limited", extra: { retryAfterSeconds: 3600 } });
  await startPurchase(await buyer(), { applications: 100 });
});
