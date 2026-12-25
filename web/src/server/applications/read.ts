import { ApiError } from "../../contract/errors";
import type { ApplicationDetail, ApplicationList, ApplicationPage, Job } from "../../contract/schema";
import { db } from "../db";
import type { Person } from "../keys";
import { later } from "../later";
import { questionOf } from "./form";
import { refreshDue } from "./refresh";
import { applicationOf, eventOf, type Line, openJson, ROW, type Row, SHOWN } from "./row";

export async function listApplications(person: Person, list: ApplicationList): Promise<ApplicationPage> {
  const limit = list.limit ?? 50;
  const [page, counted] = await Promise.all([
    db().query<Row>(
      `SELECT ${ROW} FROM applications
       WHERE person_id = $1 AND ($2::text IS NULL OR ${SHOWN} = $2) AND ($3::text IS NULL OR (created_at, id) <
         (SELECT created_at, id FROM applications AS last WHERE last.person_id = $1 AND last.id::text = $3))
       ORDER BY created_at DESC, id DESC LIMIT $4`,
      [person.id, list.status ?? null, list.cursor ?? null, limit + 1],
    ),
    db().query<{ shown: ApplicationDetail["status"]; count: number }>(
      `SELECT ${SHOWN} AS shown, count(*)::int AS count FROM applications WHERE person_id = $1 GROUP BY 1`,
      [person.id],
    ),
  ]);
  keepUp(person);
  const applications = page.rows.slice(0, limit).map(applicationOf);
  const count = (...statuses: string[]) =>
    counted.rows.reduce((sum, row) => sum + (statuses.includes(row.shown) ? row.count : 0), 0);
  return {
    applications,
    nextCursor: page.rows.length > limit ? (applications.at(-1)?.applicationId ?? null) : null,
    counts: {
      waiting: count("needs_review", "needs_answers"),
      sending: count("sending"),
      sent: count("sent", "not_confirmed"),
      failed: count("failed"),
    },
  };
}

export async function readApplication(person: Person, applicationId: string): Promise<ApplicationDetail> {
  const row = await rowOf(person, applicationId);
  keepUp(person);
  const sent = row.shown === "sent" || row.shown === "not_confirmed" || row.shown === "sending";
  return {
    ...applicationOf(row),
    questions: row.shown === "needs_answers" ? (eventOf(row)?.questions ?? []).map(questionOf) : [],
    answers: sent && row.answers ? openJson<Line[]>("answers", person.id, row.answers) : [],
  };
}

/** Someone is looking, so what may have changed is read once they have their answer. The next look shows it. */
function keepUp({ id }: Person): void {
  later("refresh_failed", () => refreshDue({ personId: id }));
}

export async function rowOf(person: Person, applicationId: string): Promise<Row & { answers: Buffer | null }> {
  const { rows } = await db().query<Row & { answers: Buffer | null }>(
    `SELECT ${ROW}, answers FROM applications WHERE person_id = $1 AND id::text = $2`,
    [person.id, applicationId],
  );
  if (!rows[0]) throw new ApiError(404, "application_not_found", "This application is not in your list.");
  return rows[0];
}

/** The application as it is now, after something was done to it. */
export async function applicationNow(person: Person, applicationId: string) {
  return applicationOf(await rowOf(person, applicationId));
}

/** The application that stands for each of these jobs, by listing id. One that failed is no reason not to try again. */
export async function applicationsFor(person: Person, listingIds: string[]): Promise<Map<string, Standing>> {
  const { rows } = await db().query<Row & { listing_id: string }>(
    `SELECT ${ROW} FROM applications WHERE person_id = $1 AND listing_id = ANY($2) AND blocks_job`,
    [person.id, listingIds],
  );
  return new Map(rows.map((row) => [row.listing_id, { applicationId: row.id, status: row.shown }]));
}

type Standing = NonNullable<Job["application"]>;
