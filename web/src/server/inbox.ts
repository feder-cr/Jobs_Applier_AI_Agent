// A person's AIHawk inbox: its address, and what companies wrote to it. The headers are kept here to show the newest
// first (new-mail.ts). The text of a message is read from the API when someone opens it.
import { ApiError } from "../contract/errors";
import type { Message, MessageDetail, MessagePage, PageInput, Profile } from "../contract/schema";
import { open } from "./crypto";
import { db } from "./db";
import type { Person } from "./keys";
import { waitFor } from "./limits";
import { fetchNew, headersOf } from "./new-mail";
import { clean, cleanLine, plainText } from "./text";
import { APIError, serviceFor } from "./tsenta/client";

/** Where companies write to them. It is made with their first application. */
export async function addressFor(person: Person, { mail, details }: Profile): Promise<string> {
  if (mail.address) return mail.address;
  const deleting = await db().query("SELECT 1 FROM people WHERE id = $1 AND delete_due_at IS NOT NULL", [person.id]);
  // The end of a deletion would take a new inbox away with the old one.
  if (deleting.rowCount) throw stillDeleting();
  const { firstName, lastName } = details;
  const address = await serviceFor(person.id)
    .createInbox({ firstName, lastName })
    .catch((error) => {
      throw error instanceof APIError && error.code === "member_unavailable" ? stillDeleting() : error;
    });
  await db().query("UPDATE profiles SET inbox_address = $2 WHERE person_id = $1", [person.id, address]);
  return address;
}

const stillDeleting = () =>
  new ApiError(503, "try_later", "Your data is still being deleted. Try again in a few minutes.");

export async function readInbox(person: Person, { limit = 50, cursor }: PageInput): Promise<MessagePage> {
  if (!cursor && (await mayHaveMail(person))) await fetchNew();
  const { rows } = await db().query<{ message_id: string; content: Buffer }>(
    `SELECT message_id, content FROM inbox_messages
     WHERE person_id = $1 AND ($2::text IS NULL OR (received_at, message_id) <
       (SELECT received_at, message_id FROM inbox_messages WHERE person_id = $1 AND message_id = $2))
     ORDER BY received_at DESC, message_id DESC LIMIT $3`,
    [person.id, cursor ?? null, limit + 1],
  );
  const page = rows.slice(0, limit);
  return {
    messages: page.map(({ content }) => JSON.parse(open("inbox", person.id, content).toString()) as Message),
    nextCursor: rows.length > limit ? (page.at(-1)?.message_id ?? null) : null,
  };
}

/** The schedule reads the mail once a minute anyway. */
async function mayHaveMail({ id }: Person): Promise<boolean> {
  const has = await db().query("SELECT 1 FROM profiles WHERE person_id = $1 AND inbox_address IS NOT NULL", [id]);
  return has.rowCount === 1 && (await waitFor("inbox_opened", "everyone")) === 0;
}

export async function readMessage(person: Person, messageId: string): Promise<MessageDetail> {
  const message = await serviceFor(person.id)
    .message(messageId)
    .catch((error) => {
      if (!(error instanceof APIError && error.status === 404)) throw error;
      throw new ApiError(404, "message_not_found", "This message is not in your inbox.");
    });
  const text = message.text?.trim() ? clean(message.text) : plainText(message.html ?? "");
  return { ...headersOf(message), to: cleanLine(message.to), text };
}
