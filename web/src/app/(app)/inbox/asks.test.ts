import { expect, test } from "bun:test";
import { adasMail } from "@/site/fake/people";
import { asksSomething } from "./asks";

const NOW = Date.parse("2026-12-24T12:00:00Z");
const mail = (subject: string, preview = "", more = {}) => ({
  subject,
  preview,
  isCode: false,
  receivedAt: "2026-12-23T12:00:00Z",
  ...more,
});

test("of Ada's mail, only the invitation waits for her", () => {
  const asks = adasMail(NOW).filter((message) => asksSomething(message, NOW));
  expect(asks.map(({ messageId }) => messageId)).toEqual(["msg_1"]);
});

test("what companies write when they want something back", () => {
  for (const [subject, preview] of [
    ["Interview at Northwind", "Hello Ada, please choose a time for a call next week."],
    ["Your application", "We'd love to meet you. When are you available?"],
    ["Next step", "We invite you to a short interview with the team."],
    ["Backend Engineer", "Could you send us two references?"],
    ["Backend Engineer", "Please complete the coding test by Friday."],
  ] as const) {
    expect([subject, asksSomething(mail(subject, preview), NOW)]).toEqual([subject, true]);
  }
});

test("thanks, refusals, maybes and notices ask nothing", () => {
  for (const preview of [
    "Thank you for applying. We will review your application.",
    "Unfortunately we cannot offer you a first call.",
    "If your profile fits, we would like to talk to you in the coming weeks.",
    "This mailbox is not read. Please do not reply to this email.",
    "We have decided to go on with other candidates.",
  ]) {
    expect([preview, asksSomething(mail("Your application", preview), NOW)]).toEqual([preview, false]);
  }
});

test("codes never wait, and nothing waits for ever", () => {
  const invites = "Pick a time that suits you.";
  expect(asksSomething(mail("Your code", invites, { isCode: true }), NOW)).toBe(false);
  expect(asksSomething(mail("Hello", invites, { receivedAt: "2026-12-01T12:00:00Z" }), NOW)).toBe(false);
});
