import { createHash } from "node:crypto";
import { deflateRawSync, inflateRawSync } from "node:zlib";
import { ApiError } from "../contract/errors";
import type { Job, JobDetail, JobPage, JobSearch } from "../contract/schema";
import { scoresFor } from "./ai";
import { applicationsFor } from "./applications/read";
import { jobNow, pageOfJobs } from "./catalog";
import { open, seal } from "./crypto";
import { inTurn } from "./in-turn";
import { planOf, type Step, type Wish } from "./job-plan";
import { jobOf } from "./job-words";
import type { Person } from "./keys";
import { logFailure } from "./log";
import { readProfile } from "./profile";
import { tailoredStateFor } from "./resume";
import { plainText } from "./text";
import { APIError, type CatalogJob } from "./tsenta/client";
import { isOurTrouble, outcomeOf } from "./tsenta/outcome";

/** What one page may cost: everyone who searches here shares one limit for it. */
const SEARCHES = 4;
const AT_ONCE = 3;
const CURSOR_LENGTH = 4000;

/** How far a search has come. It travels in the cursor, sealed, so nothing about it is kept here. */
interface Progress {
  wish: Wish;
  /** The searches being read, four at most: which of the plan it is, and where the API said to go on. */
  open: [step: number, cursor: string | null][];
  /** The first of the plan that was not begun. */
  next: number;
  /** Short hashes of what was shown, so that a later page does not show it again. */
  seen: string[];
}

export async function searchJobs(person: Person, search: JobSearch): Promise<JobPage> {
  const limit = search.limit ?? 50;
  const progress = search.cursor ? opened(person, search.cursor) : await begun(person, search);
  const plan = planOf(progress.wish);
  const seen = new Set(progress.seen);
  /** Places nobody here knows, until a job turns up in one. */
  const silent = new Set(plan.flatMap(({ unknownPlace }) => unknownPlace ?? []));
  const found: CatalogJob[] = [];
  let failure: unknown = null;
  let answered = false;

  for (let left = SEARCHES; left > 0 && found.length * 2 < limit; ) {
    while (progress.open.length < SEARCHES && progress.next < plan.length) progress.open.push([progress.next++, null]);
    const room = limit - found.length;
    const round = progress.open.splice(0, Math.min(left, room));
    if (round.length === 0) break;
    left -= round.length;
    const share = Math.floor(room / round.length);
    const pages = await inTurn(round, AT_ONCE, ([step, cursor]) => {
      const { query } = plan[step] as Step;
      return pageOfJobs(person, { ...query, limit: share, ...(cursor && { cursor }) });
    });
    const lists: CatalogJob[][] = [];
    for (const [at, page] of pages.entries()) {
      const [step, cursor] = round[at] as Progress["open"][number];
      if (page.status === "fulfilled") {
        answered = true;
        const { jobs, pagination } = page.value;
        lists.push(jobs);
        if (jobs.length > 0) silent.delete(plan[step]?.unknownPlace ?? "");
        if (pagination.nextCursor) progress.open.push([step, pagination.nextCursor]);
      } else {
        failure = page.reason;
        if (failure instanceof APIError && failure.code === "invalid_cursor") throw outOfDate();
        // What got no answer is left for the next page. What was refused would be refused again.
        if (failure instanceof ApiError || outcomeOf(failure) !== "refused") progress.open.push([step, cursor]);
      }
    }
    found.push(...fresh(inOrder(lists, progress.wish.sort), progress.wish.exclude, seen));
    if (failure) break;
  }
  if (!answered && failure) throw tooMany(failure) ?? failure;
  if (failure) logFailure("search_incomplete", failure, { person: person.id });

  const toCome = [...progress.open.map(([step]) => plan[step]), ...plan.slice(progress.next)];
  for (const step of toCome) silent.delete(step?.unknownPlace ?? "");
  return {
    jobs: await withTheirs(person, found.map(jobOf)),
    nextCursor: toCome.length > 0 ? sealed(person, { ...progress, seen: [...seen] }) : null,
    unknownPlaces: search.cursor ? [] : [...silent],
  };
}

/** The limit everyone shares, in words. Null when it was something else. */
function tooMany(error: unknown): ApiError | null {
  if (!(error instanceof APIError && error.status === 429) || isOurTrouble(error)) return null;
  const retryAfterSeconds = Math.ceil(error.retryAfter ?? 60);
  return new ApiError(429, "rate_limited", "Too many searches at once. Try again in a minute.", { retryAfterSeconds });
}

async function begun(person: Person, search: JobSearch): Promise<Progress> {
  const { title, place, exclude, remote, postedWithinDays, sort = "relevance" } = search;
  const given = [title, place, exclude, remote, postedWithinDays].some((value) => value !== undefined);
  const wish = given
    ? {
        titles: title ?? [],
        places: place ?? [],
        exclude: exclude ?? [],
        remote: remote ?? false,
        postedWithinDays: postedWithinDays ?? 14,
      }
    : (await readProfile(person)).search;
  return { wish: { ...wish, sort }, open: [], next: 0, seen: [] };
}

/** The best of each search first, then the second best of each. Or simply by date. */
function inOrder(lists: CatalogJob[][], sort: Wish["sort"]): CatalogJob[] {
  if (sort === "newest") return lists.flat().sort((a, b) => b.postedAt.localeCompare(a.postedAt));
  const longest = Math.max(0, ...lists.map((list) => list.length));
  return Array.from({ length: longest }, (_, rank) => lists.flatMap((list) => list[rank] ?? [])).flat();
}

/** Leaves out what was shown already, also as another listing of the same job in the same place, and unwanted titles. */
function fresh(jobs: CatalogJob[], exclude: string[], seen: Set<string>): CatalogJob[] {
  return jobs.filter((job) => {
    const name = `${job.companyName}|${job.title}`.toLowerCase();
    const keys = [job, ...(job.otherListings ?? [])].map(({ locations }) => shortHash(name, locations));
    if (unwanted(job.title, exclude) || seen.has(keys[0] as string)) return false;
    for (const key of keys) seen.add(key);
    return true;
  });
}

function shortHash(name: string, locations: string[]): string {
  const words = `${name}|${locations.toSorted().join("|").toLowerCase()}`;
  return createHash("sha256").update(words).digest("base64url").slice(0, 6);
}

/** Whole words, so that "intern" does not leave out "Internal Auditor". */
function unwanted(title: string, exclude: string[]): boolean {
  const words = (text: string) =>
    ` ${text
      .toLowerCase()
      .replace(/[^\p{L}\p{N}+#]+/gu, " ")
      .trim()} `;
  return exclude.some((one) => words(one).trim() !== "" && words(title).includes(words(one)));
}

async function withTheirs(person: Person, jobs: Omit<Job, "application" | "score">[]): Promise<Job[]> {
  const ids = jobs.map(({ listingId }) => listingId);
  const [applications, scores] = await Promise.all([applicationsFor(person, ids), scoresFor(person, ids)]);
  return jobs.map((job) => ({
    ...job,
    application: applications.get(job.listingId) ?? null,
    score: scores.get(job.listingId) ?? null,
  }));
}

export async function readJob(person: Person, listingId: string): Promise<JobDetail> {
  const found = await jobNow(person, listingId).catch((error) => {
    if (!(error instanceof APIError && (error.status === 404 || error.status === 410))) throw error;
    throw new ApiError(404, "job_not_found", "This job is not open any more.");
  });
  const [job] = await withTheirs(person, [jobOf(found)]);
  const description = plainText(found.description ?? "") || null;
  return { ...(job as Job), description, tailoredResume: await tailoredStateFor(person, listingId) };
}

const outOfDate = () => new ApiError(400, "invalid_cursor", "This list is out of date. Search again.");

/** Null when it does not fit, which ends the list. That takes a search of thousands of characters. */
function sealed(person: Person, progress: Progress): string | null {
  // The oldest hashes go first. A job shown long ago may then come once more.
  for (let seen = progress.seen; ; seen = seen.slice(Math.ceil(seen.length / 4))) {
    const plain = deflateRawSync(JSON.stringify({ ...progress, seen: seen.join("") }));
    const cursor = seal("jobs-cursor", person.id, plain).toString("base64url");
    if (cursor.length <= CURSOR_LENGTH) return cursor;
    if (seen.length === 0) return null;
  }
}

function opened(person: Person, cursor: string): Progress {
  try {
    const plain = inflateRawSync(open("jobs-cursor", person.id, Buffer.from(cursor, "base64url")));
    const { seen, ...progress } = JSON.parse(plain.toString());
    return { ...progress, seen: seen.match(/.{6}/g) ?? [] };
  } catch {
    throw outOfDate();
  }
}
