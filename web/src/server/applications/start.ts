// Applying: the person said yes to these jobs, once. Each is written down before it is sent, so that whatever fails on
// the way, no job is applied to twice and none is forgotten.
import type { PoolClient } from "pg";
import { ApiError } from "../../contract/errors";
import type { ApplyInput, ApplyResult, Profile } from "../../contract/schema";
import { giveBack, holdLeft, readLeft, take } from "../balance";
import { jobNow } from "../catalog";
import { db, transaction } from "../db";
import { all, inTurn } from "../in-turn";
import { addressFor } from "../inbox";
import type { Person } from "../keys";
import { countAgainst } from "../limits";
import { readProfile } from "../profile";
import { approvedResumeFor, type Structured, structuredFor } from "../resume";
import { keepResume, type ResumeFile } from "../resume-file";
import { APIError, type ApplicationBody } from "../tsenta/client";
import { isOurTrouble, outcomeOf } from "../tsenta/outcome";
import { applicationOf, ROW, type Row, sealJson } from "./row";
import { nameOf, send } from "./send";
import { ALREADY_APPLIED, JOB_CLOSED, NO_ANSWER, NONE_LEFT, type Refusal, refusalOf } from "./words";

const AT_ONCE = 4;

/** One job of the call. */
interface Job {
  key: string;
  listingId: string | null;
  url: string | null;
}
/** The same once it was looked up, with the resume that was made for it, if there is one. */
interface FoundJob extends Job {
  title: string | null;
  company: string | null;
  tailored: ResumeFile | null;
}

const jobOf = (wanted: ApplyInput["jobs"][number]): Job =>
  "listingId" in wanted
    ? { key: `listing:${wanted.listingId}`, listingId: wanted.listingId, url: null }
    : { key: `url:${wanted.jobUrl}`, listingId: null, url: wanted.jobUrl };

type Outcome = { ok: true; row: Row } | { ok: false; refusal: Refusal; row?: Row };

export async function apply(person: Person, input: ApplyInput): Promise<ApplyResult> {
  const jobs = new Map(input.jobs.map(jobOf).map((job) => [job.key, job]));
  const outcomes = await goOn(person, input.requestId, [...jobs.keys()]);
  const open = [...jobs.values()].filter(({ key }) => !outcomes.has(key));
  if (open.length > 0) {
    const profile = await readProfile(person);
    if (profile.ready.missing.length > 0) throw incomplete(profile);
    if ((await readLeft(person.id)).total === 0) for (const { key } of open) outcomes.set(key, noneLeft);
    else {
      // Refused ones too: each is a call on the limit that everyone's applications share, and none of them costs a thing.
      await countAgainst("jobs_sent", person.id, open.length);
      await countAgainst("jobs_sent_today", person.id, open.length);
      profile.mail.address = await addressFor(person, profile);
      for (const [key, outcome] of await begin(person, input, profile, open)) outcomes.set(key, outcome);
      // Another call had these in its hands, was refused and cleared them away. Asked once more, they say why.
      const cleared = open.filter(({ key }) => !outcomes.has(key));
      if (cleared.length > 0) {
        for (const [key, outcome] of await begin(person, input, profile, cleared)) outcomes.set(key, outcome);
      }
    }
  }

  const results = input.jobs.map(jobOf).map((job): ApplyResult["results"][number] => {
    const name = { listingId: job.listingId, jobUrl: job.url };
    const outcome = outcomes.get(job.key) ?? { ok: false, refusal: NO_ANSWER };
    if (outcome.ok) return { ...name, ok: true, application: applicationOf(outcome.row) };
    const { code, message } = outcome.refusal;
    return { ...name, ok: false, code, message, ...(outcome.row && { application: applicationOf(outcome.row) }) };
  });
  if (results.every((result) => !result.ok && result.code === NONE_LEFT.code)) {
    throw new ApiError(402, NONE_LEFT.code, NONE_LEFT.message);
  }
  return { results, applicationsLeft: await readLeft(person.id) };
}

const noneLeft: Outcome = { ok: false, refusal: NONE_LEFT };

function incomplete({ ready }: Profile): ApiError {
  const words = { resume: "your resume", details: "your details" };
  const missing = new Intl.ListFormat("en-US").format(ready.missing.map((part) => words[part]));
  return new ApiError(409, "profile_incomplete", `Before you apply, add ${missing}.`, { missing: ready.missing });
}

/** The same call came before and its answer was lost: what it began goes on, and nothing begins twice. */
async function goOn(person: Person, requestId: string, keys: string[]): Promise<Map<string, Outcome>> {
  const { rows: begun } = await db().query<Row>(
    `SELECT ${ROW} FROM applications WHERE person_id = $1 AND request_id = $2 AND job_key = ANY($3)`,
    [person.id, requestId, keys],
  );
  const outcomes = new Map<string, Outcome>();
  const waiting = begun.filter(({ state }) => state === "accepting");
  const sent = await inTurn(waiting, AT_ONCE, async ({ id, job_key }) => {
    const refusal = await send(person.id, id);
    if (refusal) outcomes.set(job_key, { ok: false, refusal });
  });
  all(sent);
  return new Map([...(await cameOf(begun.map(({ id }) => id))), ...outcomes]);
}

/** What the rows this call sent say now. One that is gone was refused in another call, and says nothing here. */
async function cameOf(ids: string[]): Promise<Map<string, Outcome>> {
  const { rows } = await db().query<Row>(`SELECT ${ROW} FROM applications WHERE id = ANY($1)`, [ids]);
  const outcome = (row: Row): Outcome =>
    row.state === "refused" ? { ok: false, refusal: refusalOf(row.refusal_code) } : { ok: true, row };
  return new Map(rows.map((row) => [row.job_key, outcome(row)]));
}

async function begin(person: Person, input: ApplyInput, profile: Profile, jobs: Job[]): Promise<Map<string, Outcome>> {
  const outcomes = new Map<string, Outcome>();
  for (const job of jobs) {
    const row = await standing(person, job);
    if (row) outcomes.set(job.key, { ok: false, refusal: ALREADY_APPLIED, row });
  }

  const found: FoundJob[] = [];
  const free = jobs.filter(({ key }) => !outcomes.has(key));
  for (const read of all(await inTurn(free, AT_ONCE, (job) => lookUp(person, job)))) {
    if ("refusal" in read) outcomes.set(read.key, { ok: false, refusal: read.refusal });
    else found.push(read);
  }
  const structured = await structuredFor(person);
  const { ids, over } = await transaction((on) => writeDown(on, person, input, found, profile, structured));

  let everyJob: Refusal | null = null;
  const sent = await inTurn(found, AT_ONCE, async (job) => {
    const id = ids.get(job.key);
    if (!id) return; // another call was faster, and has it now
    const refusal: Refusal | null = everyJob ?? (await send(person.id, id));
    if (!refusal) return;
    if (refusal.everyJob) everyJob = refusal;
    await clear(person, id);
    const row = refusal.code === ALREADY_APPLIED.code ? await standing(person, job) : undefined;
    outcomes.set(job.key, { ok: false, refusal, row });
  });
  all(sent);

  for (const [key, outcome] of await cameOf([...ids.values()])) outcomes.set(key, outcome);
  // This same call may be running a second time and have the others in its hands. Both then say the same about them.
  const others = jobs.map(({ key }) => key).filter((key) => !ids.has(key));
  for (const [key, outcome] of await goOn(person, input.requestId, others)) outcomes.set(key, outcome);
  for (const job of found.filter(({ key }) => !outcomes.has(key))) {
    const row = await standing(person, job);
    if (row) outcomes.set(job.key, { ok: false, refusal: ALREADY_APPLIED, row });
    else if (over.has(job.key)) outcomes.set(job.key, noneLeft);
  }
  return outcomes;
}

/**
 * Whoever asked is told right here, so what was refused needs no line in their list. One that was not even sent, because
 * the one before it was refused for all of them, is given back here.
 */
async function clear(person: Person, id: string): Promise<void> {
  await transaction(async (on) => {
    await holdLeft(person.id, on);
    const { rowCount } = await on.query("SELECT 1 FROM applications WHERE id = $1 AND state <> 'accepted' FOR UPDATE", [
      id,
    ]);
    if (!rowCount) return;
    await giveBack(id, on);
    await on.query("DELETE FROM applications WHERE id = $1", [id]);
  });
}

/** The application that stands in the way of another one for this job, whether it was sent by listing or by address. */
async function standing(person: Person, { key, listingId, url }: Job): Promise<Row | undefined> {
  const { rows } = await db().query<Row>(
    `SELECT ${ROW} FROM applications
     WHERE person_id = $1 AND blocks_job AND (job_key = $2 OR listing_id = $3 OR job_url = $4) LIMIT 1`,
    [person.id, key, listingId, url],
  );
  return rows[0];
}

async function lookUp(person: Person, job: Job): Promise<FoundJob | { key: string; refusal: Refusal }> {
  if (!job.listingId) return { ...job, title: null, company: null, tailored: null };
  const tailored = await approvedResumeFor(person, job.listingId);
  try {
    const listing = await jobNow(person, job.listingId);
    const [title, company] = nameOf(listing);
    return { ...job, url: listing.url, title, company, tailored };
  } catch (error) {
    if (error instanceof APIError && error.status === 404) return { key: job.key, refusal: JOB_CLOSED };
    // They may be able to apply all the same, also when too many jobs were read. The list then has no title to show.
    const later = error instanceof ApiError || (error instanceof APIError && error.status === 429);
    if (later || isOurTrouble(error) || outcomeOf(error) === "refused") {
      return { ...job, title: null, company: null, tailored };
    }
    return { key: job.key, refusal: NO_ANSWER };
  }
}

/**
 * Takes an application for each row it writes, in the order the person gave, for as long as there are any left. Returns
 * the ids of the rows by the keys of their jobs: a job someone began in the meantime gets none. `over` are the jobs there
 * was nothing left for.
 */
async function writeDown(
  on: PoolClient,
  person: Person,
  input: ApplyInput,
  jobs: FoundJob[],
  profile: Profile,
  structured: Structured | null,
): Promise<{ ids: Map<string, string>; over: Set<string> }> {
  // Held from here on, so that no deletion and no new upload drops the file these applications still need.
  const left = await holdLeft(person.id, on);
  const { rows } = await on.query<{ id: string; fileName: string }>(
    `SELECT resume_versions.id, file_name AS "fileName"
     FROM profiles JOIN resume_versions ON resume_versions.id = resume_version_id
     WHERE profiles.person_id = $1`,
    [person.id],
  );
  const usual = rows[0];
  if (!usual) throw incomplete({ ...profile, ready: { ...profile.ready, missing: ["resume"] } });
  const review = input.review ?? true;
  const ids = new Map<string, string>();
  const over = new Set<string>();
  for (const job of jobs) {
    if (ids.size === left.total) {
      over.add(job.key);
      continue;
    }
    const resume = job.tailored ? await keepResume(person.id, job.tailored, on) : usual;
    const { rows: written } = await on.query<{ id: string }>(
      // Sent by this call. Should it break off, the row is due once no call can still be running.
      `INSERT INTO applications (person_id, request_id, job_key, listing_id, job_url, title, company, review, request,
         resume_version_id, resume_file_name, tailored, next_read_at)
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, now() + interval '10 minutes')
       ON CONFLICT DO NOTHING RETURNING id`,
      [
        person.id,
        input.requestId,
        job.key,
        job.listingId,
        job.url,
        job.title,
        job.company,
        review,
        sealJson("request", person.id, bodyFor(job, profile, review, structured)),
        resume.id,
        resume.fileName,
        job.tailored !== null,
      ],
    );
    if (written[0]) ids.set(job.key, written[0].id);
  }
  await take(person.id, ids.size, on);
  return { ids, over };
}

/** Everything but the PDF, exactly as it will be sent. */
function bodyFor(job: Job, profile: Profile, review: boolean, structured: Structured | null): ApplicationBody {
  const { details, mail } = profile;
  const { country, postalCode, city, state, linkedin, github, website } = details;
  // The API wants the country they live in first.
  const mayWork = details.workAuthorizations.toSorted(
    (a, b) => Number(b.country === country) - Number(a.country === country),
  );
  const links = {
    ...structured?.links,
    ...(linkedin && { linkedin }),
    ...(github && { github }),
    ...(website && { website }),
  };
  return {
    ...(job.listingId ? { listingId: job.listingId } : { jobUrl: job.url ?? "" }),
    reviewBeforeSubmit: review,
    candidate: {
      ...structured,
      firstName: details.firstName,
      lastName: details.lastName,
      email: mail.address ?? "",
      phone: details.phone,
      country,
      ...(postalCode && { postalCode }),
      ...(city && { city }),
      ...(state && { state }),
      ...(Object.keys(links).length > 0 && { links }),
      ...(mayWork.length > 0 && { workAuthorizations: mayWork }),
    },
  };
}
