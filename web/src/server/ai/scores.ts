import type { Score } from "../../contract/schema";
import { open, seal } from "../crypto";
import { db } from "../db";
import type { Person } from "../keys";
import { cleanLine } from "../text";

/** More than anyone reads. The oldest go first. */
const MOST = 5000;

export async function saveScores(person: Person, scores: { listingId: string; score: Score }[]) {
  // The last word on a job counts: Postgres refuses to write one row twice in a statement.
  const latest = new Map(scores.map(({ listingId, score }) => [listingId, score]));
  const sealed = [...latest.values()].map(({ value, reason }) =>
    seal("score", person.id, JSON.stringify({ value, reason: cleanLine(reason) })),
  );
  await db().query(
    `INSERT INTO job_scores (person_id, listing_id, content)
     SELECT $1, * FROM unnest($2::text[], $3::bytea[])
     ON CONFLICT (person_id, listing_id) DO UPDATE SET content = excluded.content, scored_at = now()`,
    [person.id, [...latest.keys()], sealed],
  );
  await db().query(
    `DELETE FROM job_scores WHERE person_id = $1 AND listing_id IN
       (SELECT listing_id FROM job_scores WHERE person_id = $1 ORDER BY scored_at DESC, listing_id OFFSET ${MOST})`,
    [person.id],
  );
  return { saved: latest.size };
}

/** The saved scores of these jobs, by listing id. */
export async function scoresFor(person: Person, listingIds: string[]): Promise<Map<string, Score>> {
  const { rows } = await db().query<{ listing_id: string; content: Buffer }>(
    "SELECT listing_id, content FROM job_scores WHERE person_id = $1 AND listing_id = ANY($2)",
    [person.id, listingIds],
  );
  return new Map(
    rows.map(({ listing_id, content }) => [listing_id, JSON.parse(open("score", person.id, content).toString())]),
  );
}
