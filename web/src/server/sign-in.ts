// Signing in: eight digits go to an email address, and whoever types them here owns it. There is no password, and no
// difference between coming back and being new until the code was right.
import { randomInt, randomUUID } from "node:crypto";
import { z } from "zod";
import type { Visitor } from "../contract/api";
import { ApiError } from "../contract/errors";
import type { SignedIn, SignInStarted, SignInVerifyInput } from "../contract/schema";
import { keyedHash } from "./crypto";
import { db, transaction } from "./db";
import { sendEmail } from "./email";
import { createKey } from "./keys";
import { countAgainst, nearby, uncount } from "./limits";
import { log, logFailure } from "./log";
import { mailboxOf, ownDomainOf } from "./mailbox";
import { TERMS_VERSION } from "./offer";

const MINUTES = 10;
const TRIES = 5;
/** Free applications cost us money, so a flood of new people stops here. */
const NEW_PEOPLE_A_DAY = 500;
/** From here on each one is in the log, for someone to look who they are. */
const MANY_A_DAY = 200;

export async function startSignIn(typed: string, visitor: Visitor): Promise<SignInStarted> {
  await countAgainst("sign_in_start", visitor.ip);
  await countAgainst("sign_in_start_nearby", nearby(visitor));
  // Strict on purpose: "x<jane@example.com>" would reach Jane too, and count as someone else.
  const email = z.email().max(254).safeParse(typed.trim().toLowerCase()).data;
  if (!email) {
    throw new ApiError(400, "invalid_email", "This does not look like an email address. Check it and try again.");
  }
  const mailbox = mailboxOf(email);
  const codes = [
    ["code", `${mailbox} ${nearby(visitor)}`],
    ["code_to_mailbox", mailbox],
    ["code_to_anyone", "everyone"],
  ] as const;
  for (const [limit, who] of codes) await countAgainst(limit, who);
  const id = randomUUID();
  // Eight, because ten codes an hour with five tries each would find one of six digits within months.
  const code = String(randomInt(100_000_000)).padStart(8, "0");
  await db().query(
    "INSERT INTO sign_ins (id, email, code, expires_at) VALUES ($1, $2, $3, now() + make_interval(mins => $4))",
    [id, email, hashOf(id, code), MINUTES],
  );
  const text = `${code} is your code to sign in to AIHawk. It works for ${MINUTES} minutes.

If you did not ask for it, ignore this email.`;
  await sendEmail({ to: email, subject: `${code} is your AIHawk code`, text }).catch(async (error) => {
    logFailure("sign_in_email_not_sent", error);
    for (const [limit, who] of codes) await uncount(limit, who);
    throw new ApiError(503, "send_failed", "The email with your code did not go out. Try again in a minute.");
  });
  return { signInId: id, sentTo: email, expiresInSeconds: MINUTES * 60 };
}

const hashOf = (id: string, code: string) => keyedHash("sign-in", `${id}:${code}`);

export async function verifySignIn(input: SignInVerifyInput, visitor: Visitor): Promise<SignedIn> {
  await countAgainst("sign_in_verify", visitor.ip);
  const email = await emailBehind(input);
  const mailbox = mailboxOf(email);
  await letIn(mailbox, visitor);
  const { person, key } = await transaction(async (on) => {
    // Of two devices with the right code, one gets here first.
    const { rowCount } = await on.query("DELETE FROM sign_ins WHERE id = $1", [input.signInId]);
    if (!rowCount) throw codeExpired();
    const { rows } = await on.query<{ id: string; created: boolean }>(
      `INSERT INTO people (email, mailbox, terms_version) VALUES ($1, $2, $3)
       ON CONFLICT (mailbox) DO UPDATE
         SET email = excluded.email, terms_version = excluded.terms_version, terms_accepted_at = now()
       RETURNING id, xmax = 0 AS created`,
      [email, mailbox, TERMS_VERSION],
    );
    const person = rows[0] as (typeof rows)[number];
    return { person, key: await createKey(person.id, input.device, "person", on) };
  });
  log("signed_in", { person: person.id, created: person.created });
  return { ...key, email, created: person.created };
}

/** The address the code was sent to. A try is counted before it is looked at, so guesses at once are not more guesses. */
async function emailBehind({ signInId, code }: SignInVerifyInput): Promise<string> {
  const { rows } = await db().query<{ email: string; fits: boolean; tries: number }>(
    `UPDATE sign_ins SET tries = tries + 1 WHERE id::text = $1 AND tries < $3 AND expires_at > now()
     RETURNING email, code = $2 AS fits, tries`,
    [signInId, hashOf(signInId, code.replace(/\D/g, "")), TRIES],
  );
  const tried = rows[0];
  if (!tried) throw codeExpired();
  if (tried.fits) return tried.email;
  const triesLeft = TRIES - tried.tries;
  if (triesLeft === 0) throw codeExpired();
  throw new ApiError(400, "wrong_code", "This is not the code we sent. Check it and try again.", { triesLeft });
}

const codeExpired = () => new ApiError(410, "code_expired", "This code does not work any more. Ask for a new one.");

/** Refuses someone new when too many came. Whoever has been here before signs in whatever the day is like. */
async function letIn(mailbox: string, visitor: Visitor): Promise<void> {
  const known = await db().query("SELECT 1 FROM people WHERE mailbox = $1", [mailbox]);
  if (known.rowCount) return;
  await countAgainst("new_person", visitor.ip);
  await countAgainst("new_person_nearby", nearby(visitor));
  const domain = ownDomainOf(mailbox);
  if (domain) await countAgainst("new_person_of_domain", domain);
  const { rows } = await db().query<{ today: number }>(
    "SELECT count(*)::int AS today FROM people WHERE created_at > now() - interval '1 day'",
  );
  const today = rows[0]?.today ?? 0;
  if (today >= MANY_A_DAY) log("MANY_NEW_PEOPLE", { today });
  if (today < NEW_PEOPLE_A_DAY) return;
  throw new ApiError(429, "sign_up_limit", "Too many people signed up today. Try again tomorrow.");
}
