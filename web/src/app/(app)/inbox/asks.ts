import type { Message } from "@/contract/schema";

const DAY = 86_400_000;
/** Nobody tells us that the person has answered, so after this long we stop saying that it waits for them. */
const FOR_DAYS = 14;

/** What people write when they want something back. Only the start of a mail is known here, so it has to be plain. */
const ASKS = [
  /\b(pick|choose|select|book|suggest|propose)\b.{0,24}\b(time|times|slot|date|day|call|appointment)\b/,
  /\b(would|we'd) (like|love) to (talk|speak|meet|chat|invite you|interview you|schedule)\b/,
  /\b(invite you|invitation) (to|for)\b.{0,40}\b(interview|call|chat|conversation|test|task|assessment|meeting)\b/,
  /\b(first|intro|introductory|phone|video) (call|interview)\b/,
  /\bwhen (are you|would you be|could you be) (available|free)\b/,
  /\b(your|send us your|share your) availability\b/,
  /\b(complete|finish|take|do) (the|this|our|a|your) .{0,30}\b(test|task|assessment|challenge|exercise|questionnaire)\b/,
  /\b(could|can|would) you (please )?(send|tell|share|confirm|let us know|answer|reply|clarify)\b/,
  /\bplease (reply|answer|respond|confirm|let us know|get back)\b/,
  /\b(waiting for|need) (your|an) (answer|reply|response|confirmation)\b/,
];
const REFUSES =
  /\b(unfortunately|regret|other (people|candidates|applicants)|not (to )?(be )?(move|moving|go|going|proceed|proceeding|progress|progressing) (forward|on|ahead|with)|unsuccessful|no longer)\b/;
/** "If we would like to talk, we write to you" asks nothing, and neither does "please do not reply". */
const NOT_NOW = /^(if|should|in case|once|when we)\b|\b(do not|don't|cannot|no need to) (reply|respond|answer)\b/;

/** Whether a mail seems to want something of the person, by its subject and first words. A guess, and shown as one. */
export function asksSomething(
  { subject, preview, isCode, receivedAt }: Pick<Message, "subject" | "preview" | "isCode" | "receivedAt">,
  now = Date.now(),
): boolean {
  if (isCode || now - Date.parse(receivedAt) > FOR_DAYS * DAY) return false;
  const words = `${subject ?? ""}. ${preview ?? ""}`.toLowerCase().replaceAll("’", "'");
  if (REFUSES.test(words)) return false;
  return words
    .split(/(?<=[.?!])\s+/)
    .some((sentence) => !NOT_NOW.test(sentence) && ASKS.some((ask) => ask.test(sentence)));
}
