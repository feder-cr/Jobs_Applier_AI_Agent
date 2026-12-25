// Mail for everyone who applied comes in one list, oldest first. One reader at a time goes on where the last one ended,
// and gives each message to its person.
import type { PoolClient } from "pg";
import type { Message } from "../contract/schema";
import { seal } from "./crypto";
import { db, transaction } from "./db";
import { logFailure } from "./log";
import { cleanLine } from "./text";
import { APIError, everyonesMail, type InboxMessage, type MailPage } from "./tsenta/client";

const PAGES_AT_ONCE = 5;

/** When the API is out of reach, what came earlier is still an answer, so nothing here fails whoever asked. */
export async function fetchNew(): Promise<void> {
  try {
    for (let pages = 0, more = true; more && pages < PAGES_AT_ONCE; pages++) more = await transaction(readPage);
  } catch (error) {
    // Read again from the start next time. What is here already is not kept twice.
    if (error instanceof APIError && error.code === "invalid_cursor") {
      await db().query("UPDATE service_state SET mail_cursor = NULL");
    }
    logFailure("mail_not_read", error);
  }
}

/** Returns whether there is more. */
async function readPage(on: PoolClient): Promise<boolean> {
  const { rows } = await on.query<{ mail_cursor: string | null }>(
    "SELECT mail_cursor FROM service_state FOR UPDATE SKIP LOCKED",
  );
  if (!rows[0]) return false; // someone else is reading
  const cursor = rows[0].mail_cursor;
  const page = await everyonesMail(cursor);
  await keep(page.messages, on);
  await on.query("UPDATE service_state SET mail_cursor = $1", [page.nextCursor ?? cursor]);
  return page.hasMore;
}

/** Mail for someone whose data was deleted goes nowhere. */
async function keep(messages: MailPage["messages"], on: PoolClient): Promise<void> {
  // Held, so that a deletion that runs at this moment comes after and takes the mail along.
  const { rows } = await on.query<{ person_id: string }>(
    `SELECT person_id FROM profiles WHERE person_id = ANY($1::uuid[]) AND inbox_address IS NOT NULL
     ORDER BY person_id FOR KEY SHARE`,
    [messages.map(({ personId }) => personId)],
  );
  const known = new Set(rows.map(({ person_id }) => person_id));
  for (const { personId, ...sent } of messages) {
    if (!personId || !known.has(personId)) continue;
    const message = headersOf(sent);
    await on.query(
      `INSERT INTO inbox_messages (person_id, message_id, received_at, content, untold) VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT DO NOTHING`,
      [
        personId,
        message.messageId,
        message.receivedAt,
        seal("inbox", personId, JSON.stringify(message)),
        !message.isCode,
      ],
    );
  }
}

export function headersOf(message: Omit<InboxMessage, "externalUserId">): Message {
  const line = (text: string | null) => cleanLine(text ?? "") || null;
  return {
    messageId: message.messageId,
    from: cleanLine(message.from),
    fromName: line(message.fromName),
    subject: line(message.subject),
    preview: line(message.snippet),
    receivedAt: message.receivedAt,
    isCode: message.verification,
  };
}
