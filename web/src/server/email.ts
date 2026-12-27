// The emails AIHawk sends: a few lines of text each, through Resend.
// https://resend.com/docs/api-reference/emails/send-email.md
import { randomUUID } from "node:crypto";
import { env } from "./env";
import { log } from "./log";

export interface Email {
  to: string;
  subject: string;
  text: string;
  /** The same for an email that is sent again because nobody knows whether it went out. It then arrives once. */
  key?: string;
}

export async function sendEmail(email: Email): Promise<void> {
  const { EMAIL_API_URL, EMAIL_API_KEY, EMAIL_FROM } = env();
  if (!EMAIL_API_KEY || !EMAIL_FROM) {
    if (process.env.NODE_ENV !== "production") {
      return console.log(`An email to ${email.to}, not sent without EMAIL_API_KEY and EMAIL_FROM.`, email);
    }
    log("EMAIL_API_KEY_OR_EMAIL_FROM_IS_MISSING");
    throw new Error("There is no way to send email.");
  }
  const request = {
    method: "POST",
    headers: {
      Authorization: `Bearer ${EMAIL_API_KEY}`,
      "Content-Type": "application/json",
      "Idempotency-Key": email.key ?? randomUUID(), // the second try below is the same email
    },
    body: JSON.stringify({ from: EMAIL_FROM, to: [email.to], subject: email.subject, text: email.text }),
  };
  const send = () => fetch(new URL("/emails", EMAIL_API_URL), { ...request, signal: AbortSignal.timeout(8000) });
  let answer = await send().catch(() => null);
  if (!answer || answer.status === 429 || answer.status >= 500) {
    // Its limit is one of requests in a second. Whoever waits for a code can wait for two.
    const wait = answer?.status === 429 ? Number(answer.headers.get("Retry-After")) || 1 : 0;
    await new Promise((resolve) => setTimeout(resolve, Math.min(wait, 2) * 1000));
    answer = await send();
  }
  if (answer.ok) return;
  const refused = (await answer.json().catch(() => null)) as { name?: string } | null;
  // Its status and its code go to the log. Its message can quote the address.
  throw Object.assign(new Error("The email was not taken."), { status: answer.status, code: refused?.name });
}
