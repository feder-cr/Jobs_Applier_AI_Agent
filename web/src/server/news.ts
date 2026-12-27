// Tells people by email that a company wrote: one email for all that came, and at most one in half an hour. A message
// waits here until an email about it went out, for a day at most.
import type { Message } from "../contract/schema";
import { open } from "./crypto";
import { db } from "./db";
import { type Email, sendEmail } from "./email";
import { env } from "./env";
import { inTurn } from "./in-turn";
import { logFailure } from "./log";

const PEOPLE = 40;
const AT_ONCE = 5;
const UNTOLD = "untold AND received_at > now() - interval '1 day'";

/** Called every minute. */
export async function tellPeople(): Promise<void> {
  const { rows } = await db().query<{ id: string; email: string }>(
    `WITH due AS (
       SELECT id FROM people WHERE (told_at IS NULL OR told_at < now() - interval '30 minutes')
         AND id IN (SELECT person_id FROM inbox_messages WHERE ${UNTOLD})
       ORDER BY told_at NULLS FIRST LIMIT $1 FOR NO KEY UPDATE SKIP LOCKED
     )
     UPDATE people SET told_at = now() FROM due WHERE people.id = due.id RETURNING people.id, people.email`,
    [PEOPLE],
  );
  await inTurn(rows, AT_ONCE, async ({ id, email }) => {
    try {
      await tell(id, email);
    } catch (error) {
      logFailure("news_not_sent", error, { person: id });
      // Due again the next time, after those who have not had their turn yet.
      await db().query("UPDATE people SET told_at = now() - interval '30 minutes' WHERE id = $1", [id]);
    }
  });
}

async function tell(personId: string, email: string): Promise<void> {
  const { rows } = await db().query<{ message_id: string; content: Buffer }>(
    `SELECT message_id, content FROM inbox_messages WHERE person_id = $1 AND ${UNTOLD}
     ORDER BY received_at DESC, message_id DESC`,
    [personId],
  );
  if (!rows[0]) return; // they deleted their data in the meantime
  const newest = JSON.parse(open("inbox", personId, rows[0].content).toString()) as Message;
  await sendEmail({ ...aboutMail(email, newest, rows.length - 1), key: `${rows[0].message_id} ${rows.length}` });
  await db().query("UPDATE inbox_messages SET untold = false WHERE person_id = $1 AND message_id = ANY($2)", [
    personId,
    rows.map(({ message_id }) => message_id),
  ]);
}

function aboutMail(to: string, { from, fromName, subject }: Message, more: number): Email {
  const name = unlinked(fromName ?? "").slice(0, 40);
  // Anyone who knows the address can write to it, and must not speak as us.
  const who = !name || /a\W*i\W*h\W*a\W*w\W*k/i.test(name) ? from.slice(0, 100) : name;
  return {
    to,
    subject: `${who} wrote to you`,
    text: `${who === name ? `${name} (${from.slice(0, 100)})` : who} wrote to your AIHawk inbox.

Subject: ${unlinked(subject ?? "").slice(0, 200) || "(none)"}
${more > 0 ? `\nThere ${more === 1 ? "is 1 more new message" : `are ${more} more new messages`}.\n` : ""}
Read it here: ${new URL("/inbox", env().SITE_URL).href}`,
  };
}

/** Without web addresses, which a mail program would turn into links: the one to the inbox is to be the only one. */
function unlinked(text: string): string {
  return text
    .replace(/\S*:\/\/\S*/g, "")
    .replace(/(?<=[\p{L}\p{N}])\.(?=\p{L})/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}
