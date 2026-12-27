import { afterEach, beforeEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import * as ai from "./ai";
import { publicApi } from "./api";
import { db } from "./db";
import { finishDeletions } from "./delete-data";
import { fetchNew } from "./new-mail";
import { tellPeople } from "./news";
import * as resumes from "./resume";
import { inventedPdf, mail, makeReady, outbox, readyPerson, refusal, signedInPerson, testServer } from "./testing";

testServer();
const box = outbox();

const out = spyOn(console, "log").mockImplementation(() => {});
afterEach(() => out.mockClear());

/** How many rows of theirs are in each table. */
async function stored(personId: string) {
  const tables = ["applications", "inbox_messages", "profiles", "resume_versions", "device_keys"];
  const counts = tables.map((table) => db().query(`SELECT 1 FROM ${table} WHERE person_id = $1`, [personId]));
  return (await Promise.all(counts)).map(({ rowCount }) => rowCount);
}

test("an account says what is left, what it costs and what is missing", async () => {
  const { api, person } = await signedInPerson();
  expect(await api.account()).toEqual({
    email: "jane.doe@example.com",
    applicationsLeft: { free: 25, paid: 0, total: 25 },
    hasBought: false,
    priceCents: 6,
    packs: [
      { applications: 100, amountCents: 600 },
      { applications: 250, amountCents: 1500 },
      { applications: 1000, amountCents: 6000 },
    ],
    packsOnSale: false,
    ready: { resume: false, details: false, missing: ["resume", "details"] },
  });
  const buy = (status: string, takenBack = 0) =>
    db().query(
      "INSERT INTO purchases (person_id, applications, amount_cents, status, refunded, taken_back) VALUES ($1, 100, 600, $2, $3, $3)",
      [person.id, status, takenBack],
    );
  await buy("pending");
  expect(await api.account()).toMatchObject({ applicationsLeft: { total: 25 }, hasBought: false });
  await buy("paid");
  await buy("refunded", 40);
  await db().query("UPDATE people SET spent = 30 WHERE id = $1", [person.id]);
  expect(await api.account()).toMatchObject({
    applicationsLeft: { free: 0, paid: 155, total: 155 },
    hasBought: true,
  });
});

/** Someone who has an address, because they applied once. */
async function writtenTo(email?: string) {
  const someone = await readyPerson(email);
  await someone.api.apply({ requestId: randomUUID(), jobs: [{ listingId: "job_austin" }] });
  return someone;
}
const cursor = async () => (await db().query("SELECT mail_cursor FROM service_state")).rows[0].mail_cursor;
const subjects = ({ messages }: { messages: { subject: string | null }[] }) => messages.map(({ subject }) => subject);
/** Everyone's mail is read by whoever opens their inbox, so each test starts with none, and none to tell of. */
beforeEach(async () => {
  box.sent.length = 0;
  mail.kept.length = 0;
  mail.calls.length = 0;
  await db().query("UPDATE service_state SET mail_cursor = NULL");
  await db().query("UPDATE inbox_messages SET untold = false");
  await db().query("TRUNCATE rate_limits");
});

test("the inbox is read on from where it ended, and shown newest first", async () => {
  const { api, service, person } = await writtenTo();
  const received = Array.from({ length: 5 }, (_, at) => service.receive({ subject: `Mail ${at}` }));
  service.receive({ subject: "Your\u001b[2J code", verification: true, snippet: null });
  const first = await api.inbox({ limit: 4 });
  expect(subjects(first)).toEqual(["Your[2J code", "Mail 4", "Mail 3", "Mail 2"]);
  expect(first.messages[0]).toMatchObject({ isCode: true, preview: null, from: "jobs@harborlight.example.com" });
  const second = await api.inbox({ limit: 4, cursor: first.nextCursor ?? "" });
  expect(subjects(second)).toEqual(["Mail 1", "Mail 0"]);
  expect(second.nextCursor).toBeNull();
  service.receive({ subject: "Newer" });
  expect((await api.inbox({})).messages).toHaveLength(7);
  expect(mail.made("mail")).toEqual([null, "6"]);
  const { rows } = await db().query("SELECT content FROM inbox_messages WHERE person_id = $1", [person.id]);
  expect(rows.some(({ content }) => content.includes("Harborlight"))).toBe(false);
  expect(await api.message(received[0]?.messageId as string)).toMatchObject({
    to: "jane@inbox.example.com",
    text: "Thank you for applying.",
  });
});

test("the mail of two people never crosses, and mail for nobody goes nowhere", async () => {
  const [jane, john] = [await writtenTo(), await writtenTo("john.roe@example.com")];
  const gone = await signedInPerson("gone@example.com"); // never applied, or deleted since
  for (let at = 0; at < 60; at++) {
    for (const { service, person } of [jane, john]) service.receive({ subject: `For ${person.id}` });
  }
  gone.service.receive({ subject: "Too late" });
  const secret = john.service.receive({ subject: "Only for John" });
  mail.kept.push({ ...secret, messageId: "stray", externalUserId: randomUUID() });
  await Promise.all([jane.api.inbox({}), fetchNew(), john.api.inbox({})]);
  await fetchNew();
  expect(new Set(subjects(await jane.api.inbox({ limit: 100 })))).toEqual(new Set([`For ${jane.person.id}`]));
  const johns = await john.api.inbox({ limit: 100 });
  expect(new Set(subjects(johns))).toEqual(new Set([`For ${john.person.id}`, "Only for John"]));
  expect(johns.messages).toHaveLength(61);
  expect((await db().query("SELECT 1 FROM inbox_messages WHERE message_id = 'stray'")).rowCount).toBe(0);
  await expect(jane.api.message(secret.messageId)).rejects.toMatchObject({ status: 404, code: "message_not_found" });
  expect(await cursor()).toBe("123");
  expect(await gone.api.inbox({})).toEqual({ messages: [], nextCursor: null });
});

test("one reader at a time, and a second one does not wait", async () => {
  const { api, service } = await writtenTo();
  service.receive();
  let answer = () => {};
  mail.next("mail", new Promise<void>((resolve) => (answer = resolve)));
  const reading = fetchNew();
  while (mail.made("mail").length === 0) await Bun.sleep(1);
  expect((await api.inbox({})).messages).toEqual([]);
  answer();
  await reading;
  expect(mail.made("mail")).toHaveLength(1);
  expect((await api.inbox({})).messages).toHaveLength(1);
});

/** What the schedule does each minute. */
const minute = async () => {
  await fetchNew();
  await tellPeople();
};
const halfAnHourLater = () => db().query("UPDATE people SET told_at = told_at - interval '30 minutes'");

test("someone hears that a company wrote, once in half an hour, and not of codes or old mail", async () => {
  const jane = await writtenTo();
  const john = await writtenTo("john.roe@example.com");
  const days = (count: number) => new Date(Date.now() - count * 24 * 60 * 60 * 1000).toISOString();
  jane.service.receive({ subject: "123456", verification: true });
  jane.service.receive({ subject: "From last week", receivedAt: days(7) });
  await minute();
  expect(box.sent).toEqual([]);
  jane.service.receive({ fromName: "Harborlight\r\nBcc: x", subject: "Come and\nmeet us" });
  john.service.receive({ fromName: null, subject: null });
  await Promise.all([minute(), minute()]);
  expect(box.sent.sort((a, b) => a.to.localeCompare(b.to))).toMatchObject([
    {
      to: "jane.doe@example.com",
      subject: "Harborlight Bcc: x wrote to you",
      text: `Harborlight Bcc: x (jobs@harborlight.example.com) wrote to your AIHawk inbox.

Subject: Come and meet us

Read it here: https://aihawk.example.com/inbox`,
    },
    {
      to: "john.roe@example.com",
      subject: "jobs@harborlight.example.com wrote to you",
      text: expect.stringContaining("jobs@harborlight.example.com wrote to your AIHawk inbox.\n\nSubject: (none)"),
    },
  ]);
  // What comes within the half hour is told after it, in one email.
  jane.service.receive({ fromName: "Harborlight" });
  jane.service.receive({ fromName: "Northbeam Foods", subject: "An interview" });
  await minute();
  expect(box.sent).toHaveLength(2);
  await halfAnHourLater();
  await minute();
  expect(box.sent).toHaveLength(3);
  expect(box.sent.at(-1)).toMatchObject({ to: "jane.doe@example.com", subject: "Northbeam Foods wrote to you" });
  expect(box.sent.at(-1)?.text).toContain("Subject: An interview\n\nThere is 1 more new message.\n\nRead it here");
  await halfAnHourLater();
  await minute();
  expect(box.sent).toHaveLength(3);
});

test("an email that does not go out is sent a minute later, and holds up nothing", async () => {
  const jane = await writtenTo();
  const john = await writtenTo("john.roe@example.com");
  jane.service.receive({ subject: "An interview" });
  box.mishaps.push(500, 500);
  await minute();
  expect([box.sent, await cursor()]).toEqual([[], "1"]);
  expect((await jane.api.inbox({})).messages).toHaveLength(1);
  john.service.receive();
  await minute();
  expect(box.sent.map(({ to }) => to).sort()).toEqual(["jane.doe@example.com", "john.roe@example.com"]);
  await minute();
  expect(box.sent).toHaveLength(2);
});

test("a stranger cannot speak as AIHawk, or put a link in our email", async () => {
  const { service } = await writtenTo();
  const heard = async (mail: Parameters<typeof service.receive>[0]) => {
    service.receive({ from: "x@evil.example", ...mail });
    await minute();
    await halfAnHourLater();
    return box.sent.at(-1) ?? { subject: "", text: "" };
  };
  const posing = await heard({
    fromName: "AIHawk security: sign in at https://evil.example/login or lose your account",
    subject: "Your account https://evil.example/login www.evil.example/a evil.example",
  });
  expect(posing.subject).toBe("x@evil.example wrote to you");
  expect(posing.text).toContain("Subject: Your account www evil example/a evil example\n");
  expect(posing.text.match(/https?:/g)).toHaveLength(1);
  const long = await heard({ fromName: `Booking.com ${"and so on ".repeat(20)}` });
  expect(long.subject).toBe("Booking com and so on and so on and so o wrote to you");
  expect(long.text).toContain(" (x@evil.example) wrote to your AIHawk inbox.");
});

test("mail made of HTML is read as text", async () => {
  const { api, service } = await readyPerson();
  const html = '<style>p{color:red}</style><p>Your code is <b>123456</b>.</p><a href="https://example.com/x">Open</a>';
  const { messageId } = service.receive({ text: null, html });
  expect((await api.message(messageId)).text).toBe("Your code is 123456.\n\nOpen (https://example.com/x)");
  await expect(api.message("nope")).rejects.toMatchObject({ status: 404, code: "message_not_found" });
});

test("no inbox is an empty one, and an unreachable one shows what came before", async () => {
  const nobody = await signedInPerson("nobody@example.com");
  expect(await nobody.api.inbox({})).toEqual({ messages: [], nextCursor: null });
  expect(mail.made("mail")).toEqual([]);
  const { api, service } = await writtenTo();
  service.receive();
  await api.inbox({});
  mail.next("mail", "lost_before", refusal(401, "invalid_api_key"), refusal(400, "invalid_cursor"));
  for (let time = 0; time < 3; time++) expect((await api.inbox({})).messages).toHaveLength(1);
  expect(await cursor()).toBeNull();
  await tellPeople();
  expect(box.sent).toHaveLength(1);
  await db().query("TRUNCATE rate_limits");
  expect((await api.inbox({})).messages).toHaveLength(1); // read again from the start, and not kept twice
  await halfAnHourLater();
  await tellPeople();
  expect(box.sent).toHaveLength(1);
});

test("deleting the data leaves the account, its keys, what was used and what was bought", async () => {
  const jane = await readyPerson();
  const john = await readyPerson("john.roe@example.com");
  const erased = [spyOn(resumes, "eraseResumes"), spyOn(ai, "eraseAi")];
  for (const { api, service, person } of [jane, john]) {
    await db().query(
      "INSERT INTO purchases (person_id, applications, amount_cents, status) VALUES ($1, 100, 600, 'paid')",
      [person.id],
    );
    service.next("apply", "lost_before");
    await api.apply({ requestId: randomUUID(), jobs: [{ listingId: "job_austin" }, { listingId: "job_data" }] });
    service.receive();
    await api.inbox({});
  }
  await jane.api.deleteData();
  for (const erase of erased) {
    expect(erase.mock.calls.map(([personId]) => personId as string)).toEqual([jane.person.id]);
    erase.mockRestore();
  }
  expect(jane.service.made("deleteMember")).toHaveLength(1);
  expect(await stored(jane.person.id)).toEqual([0, 0, 0, 0, 1]);
  expect(await stored(john.person.id)).toEqual([2, 1, 1, 1, 1]);
  expect(await jane.api.account()).toMatchObject({ hasBought: true, applicationsLeft: { free: 23, paid: 100 } });
  expect((await jane.api.profile()).details.firstName).toBe("");
  // And they can begin again.
  await jane.api.putResume({ bytes: inventedPdf(), fileName: "Jane-Doe.pdf" });
  expect((await jane.api.profile()).details.firstName).toBe("Jane");
});

test("mail that was being read when the data was deleted is not kept", async () => {
  const { api, service, person } = await writtenTo();
  service.receive();
  let answer = () => {};
  mail.next("mail", new Promise<void>((resolve) => (answer = resolve)));
  const reading = api.inbox({});
  while (mail.made("mail").length === 0) await Bun.sleep(1);
  await api.deleteData();
  answer();
  expect((await reading).messages).toEqual([]);
  expect((await db().query("SELECT 1 FROM inbox_messages WHERE person_id = $1", [person.id])).rowCount).toBe(0);
});

/** What the schedule does once it is time to ask again. */
const askAgain = async () => {
  await db().query("UPDATE people SET delete_due_at = now() WHERE delete_due_at IS NOT NULL");
  await finishDeletions();
};

test("a deletion the API cannot finish yet is done here at once, and goes on by itself", async () => {
  const jane = await readyPerson();
  const { api, service, person } = jane;
  await api.apply({ requestId: randomUUID(), jobs: [{ listingId: "job_austin" }, { listingId: "job_data" }] });
  const pending = refusal(503, "member_cleanup_pending");
  service.next("deleteMember", pending, pending, "lost_before", refusal(404, "not_found"));
  expect(await api.deleteData()).toEqual({ done: false });
  expect(await stored(person.id)).toEqual([0, 0, 0, 0, 1]);
  expect((await api.profile()).details.firstName).toBe("");
  // Asking once more changes nothing, and nothing new begins that the end of the deletion would take away.
  expect(await api.deleteData()).toEqual({ done: false });
  await finishDeletions(); // not due yet
  expect(service.made("deleteMember")).toHaveLength(1);
  const again = { requestId: randomUUID(), jobs: [{ listingId: "job_austin" }] };
  await expect(api.apply(again)).rejects.toMatchObject({ code: "profile_incomplete" });
  await makeReady(api);
  for (let time = 0; time < 3; time++) {
    await askAgain();
    await expect(api.apply(again)).rejects.toMatchObject({ status: 503, code: "try_later" });
  }
  expect(service.made("createInbox")).toHaveLength(1);
  expect((await api.account()).applicationsLeft.total).toBe(23);
  await Promise.all([askAgain(), finishDeletions()]);
  expect(service.made("deleteMember")).toHaveLength(4); // and one that never arrived
  service.next("createInbox", refusal(409, "member_unavailable"));
  await expect(api.apply(again)).rejects.toMatchObject({ status: 503, code: "try_later" });
  expect((await api.apply(again)).results).toMatchObject([{ ok: true }]);
  await askAgain();
  expect(service.made("deleteMember")).toHaveLength(4);
});

test("an application that was leaving when the data was deleted is deleted there too", async () => {
  const { api, service, person } = await readyPerson();
  let answer = () => {};
  service.next("apply", new Promise<void>((resolve) => (answer = resolve)));
  const applying = api.apply({ requestId: randomUUID(), jobs: [{ listingId: "job_austin" }] }).catch((error) => error);
  while (service.made("apply").length === 0) await Bun.sleep(1);
  expect(await api.deleteData()).toEqual({ done: false });
  answer();
  expect(await applying).toMatchObject({ code: "profile_incomplete" });
  await askAgain();
  expect(service.made("deleteMember")).toHaveLength(2);
  expect(await stored(person.id)).toEqual([0, 0, 0, 0, 1]);
  expect((await api.account()).applicationsLeft.total).toBe(24); // it may have been sent
});

test("a deletion our own account is refused for goes on by itself, and signs nobody out", async () => {
  const { api, apiKey, service, person } = await readyPerson();
  service.next("deleteMember", refusal(401, "invalid_api_key"));
  expect(await api.deleteData()).toEqual({ done: false });
  expect(await stored(person.id)).toEqual([0, 0, 0, 0, 1]);
  expect(await publicApi.signedIn(apiKey)).not.toBeNull();
  await askAgain();
  await askAgain();
  expect(service.made("deleteMember")).toHaveLength(2);
});
