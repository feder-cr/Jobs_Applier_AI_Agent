// Jobs as the API gives them. Everyone shares what it lets us ask in a minute, so an answer is kept for ten minutes for
// whoever asks for the same, and what is not here yet counts against the one person who asks for it.
import { hashSecret } from "./crypto";
import { db } from "./db";
import type { Person } from "./keys";
import { countAgainst } from "./limits";
import { logFailure } from "./log";
import { type CatalogJobDetail, type CatalogJobsPage, type CatalogJobsQuery, serviceFor } from "./tsenta/client";

export function pageOfJobs(person: Person, query: CatalogJobsQuery): Promise<CatalogJobsPage> {
  return kept(query, async () => {
    await countAgainst("search", person.id);
    return serviceFor(person.id).searchJobs(query);
  });
}

export function jobNow(person: Pick<Person, "id">, listingId: string): Promise<CatalogJobDetail> {
  return kept({ listingId }, async () => {
    await countAgainst("job", person.id);
    return serviceFor(person.id).job(listingId);
  });
}

/** What was asked is kept as a hash, and what is kept with it is about jobs alone. */
async function kept<Answer>(asked: object, read: () => Promise<Answer>): Promise<Answer> {
  const key = hashSecret(JSON.stringify(asked));
  const { rows } = await db().query<{ answer: Answer }>(
    "SELECT answer FROM catalog WHERE key = $1 AND ends_at > now()",
    [key],
  );
  if (rows[0]) return rows[0].answer;
  const answer = await read();
  await db()
    .query(
      `INSERT INTO catalog (key, answer, ends_at) VALUES ($1, $2, now() + interval '10 minutes')
       ON CONFLICT (key) DO UPDATE SET answer = excluded.answer, ends_at = excluded.ends_at`,
      [key, JSON.stringify(answer)],
    )
    .catch((error) => logFailure("answer_not_kept", error)); // it is an answer all the same
  return answer;
}
