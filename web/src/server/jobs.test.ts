import { afterEach, beforeEach, expect, spyOn, test } from "bun:test";
import { randomUUID } from "node:crypto";
import { deflateRawSync } from "node:zlib";
import * as ai from "./ai";
import { seal } from "./crypto";
import { db } from "./db";
import { EMPTY_SEARCH } from "./details";
import { fits, planOf, type Wish } from "./job-plan";
import { inventedJob, readyPerson, refusal, signedInPerson, testServer } from "./testing";
import type { CatalogJobsQuery } from "./tsenta/client";
import type { FakeService } from "./tsenta/fake";

testServer();

const out = spyOn(console, "log").mockImplementation(() => {});
// What was found is kept for everyone, and each test has jobs of its own.
beforeEach(() => db().query("TRUNCATE catalog"));
afterEach(() => out.mockClear());

const wish = (more: Partial<Wish>): Wish => ({ ...EMPTY_SEARCH, sort: "relevance", ...more });
const asked = (more: Partial<Wish>) =>
  planOf(wish(more)).map(({ query: { canApply, postedWithinDays, sort, ...query } }) => query);
const searches = (service: FakeService) => service.made("searchJobs") as CatalogJobsQuery[];
const ids = ({ jobs }: { jobs: { listingId: string }[] }) => jobs.map(({ listingId }) => listingId);
const days = (count: number) => new Date(Date.now() - count * 24 * 60 * 60 * 1000).toISOString();
/** So many jobs with this title, the newest first. */
const many = (count: number, title: string, more: Partial<ReturnType<typeof inventedJob>> = {}) =>
  Array.from({ length: count }, (_, at) =>
    inventedJob({
      listingId: `${title}-${at}`,
      title,
      companyName: `Company ${at}`,
      postedAt: new Date(Date.now() - at * 60_000).toISOString(),
      ...more,
    }),
  );

test("each title is looked for in each place, the first ones first", () => {
  expect(asked({ titles: ["Nurse", "Midwife"], places: ["Austin, TX", "Germany"] })).toEqual([
    { q: "Nurse", city: "Austin", state: "TX", country: "US" },
    { q: "Midwife", city: "Austin", state: "TX", country: "US" },
    { q: "Nurse", country: "DE" },
    { q: "Midwife", country: "DE" },
  ]);
});

test("remote adds remote jobs in the same countries, and means anywhere without a place", () => {
  expect(asked({ titles: ["Nurse"], places: ["Berlin"], remote: true })).toEqual([
    { q: "Nurse", city: "Berlin", country: "DE" },
    { q: "Nurse", country: "DE", workplaceType: "REMOTE" },
  ]);
  expect(asked({ titles: ["Nurse"], places: ["Germany"], remote: true })).toEqual([{ q: "Nurse", country: "DE" }]);
  expect(asked({ titles: ["Nurse"], remote: true })).toEqual([{ q: "Nurse", workplaceType: "REMOTE" }]);
  expect(asked({ titles: ["Nurse"], places: ["remote"], remote: true })).toEqual([
    { q: "Nurse", workplaceType: "REMOTE" },
  ]);
});

test("without a title a city is enough, and a country is read level by level", () => {
  expect(asked({ places: ["Berlin", "berlin"] })).toEqual([{ city: "Berlin", country: "DE" }]);
  expect(asked({ places: ["Germany"] }).map(({ jobType }) => jobType)).toEqual([
    "MID_LEVEL",
    "EXPERIENCED",
    "ENTRY_LEVEL",
    "INTERNSHIP",
  ]);
  expect(planOf(wish({})).every(({ query }) => query.canApply)).toBe(true);
});

test("a way of working is looked for in the places, and remote in their countries", () => {
  const where = (more: Partial<Wish>) => asked({ titles: ["Nurse"], ...more }).map(({ q: _, ...query }) => query);
  expect(where({ places: ["Berlin"], workplace: ["remote"] })).toEqual([{ country: "DE", workplaceType: "REMOTE" }]);
  expect(where({ places: ["Berlin"], workplace: ["onsite", "remote"] })).toEqual([
    { city: "Berlin", country: "DE", workplaceType: "ONSITE" },
    { country: "DE", workplaceType: "REMOTE" },
  ]);
  expect(where({ workplace: ["hybrid"] })).toEqual([{ workplaceType: "HYBRID" }]);
  expect(where({ workplace: ["hybrid", "remote"] })).toEqual([
    { workplaceType: "HYBRID" },
    { workplaceType: "REMOTE" },
  ]);
  // All of them is every job there is, and beside a place also the remote ones of its country.
  expect(where({ workplace: ["remote", "hybrid", "onsite"] })).toEqual([{}]);
  // The same when it was saved, and `remote` with it.
  expect(where({ workplace: ["remote", "hybrid", "onsite"], remote: true })).toEqual([{}]);
  expect(where({ places: ["Berlin"], workplace: ["remote", "hybrid", "onsite"] })).toEqual(
    where({ places: ["Berlin"], remote: true }),
  );
  // What was ticked says more than a word among the places.
  expect(where({ places: ["Remote, Germany"], workplace: ["onsite"] })).toEqual([
    { country: "DE", workplaceType: "ONSITE" },
  ]);
  // A place nobody knows is still asked for, or nobody would hear that it is unknown.
  expect(planOf(wish({ titles: ["Nurse"], places: ["Atlantis"], workplace: ["remote"] }))[0]).toMatchObject({
    query: { city: "Atlantis", workplaceType: "REMOTE" },
    unknownPlace: "Atlantis",
  });
});

test("each choice is a search of its own, and all of them are the same as none", () => {
  expect(asked({ titles: ["Nurse"], level: ["entry", "senior"], employment: ["contract"] })).toEqual([
    { q: "Nurse", jobType: "ENTRY_LEVEL", employmentType: "CONTRACT" },
    { q: "Nurse", jobType: "EXPERIENCED", employmentType: "CONTRACT" },
  ]);
  const all = { level: ["internship", "entry", "mid", "senior"], employment: ["full_time", "part_time", "contract"] };
  expect(asked({ titles: ["Nurse"], ...(all as Partial<Wish>) })).toEqual([{ q: "Nurse" }]);
  // A field, a company or a level is enough to look for: no title is needed then.
  expect(asked({ field: ["data"] })).toEqual([{ roleFamily: "DATA_SCIENCE" }, { roleFamily: "DATA" }]);
  expect(asked({ company: ["Harborlight"] })).toEqual([{ companyName: "Harborlight" }]);
  expect(asked({ level: ["mid"] })).toEqual([{ jobType: "MID_LEVEL" }]);
  expect(asked({ titles: ["Nurse"], visa: true, noClearance: true })).toEqual([
    { q: "Nurse", employerH1b: true, excludeClearance: true, excludeCitizenOnly: true },
  ]);
});

test("pay is asked for a year, and by the hour or the month as people there say it", () => {
  expect(asked({ titles: ["Nurse"], payFrom: 104_000, payCurrency: "USD" })).toEqual([
    { q: "Nurse", salaryMin: 104_000, salaryCurrency: "USD", salaryPeriod: "yearly" },
    { q: "Nurse", salaryMin: 50, salaryCurrency: "USD", salaryPeriod: "hourly" },
  ]);
  expect(asked({ titles: ["Nurse"], payFrom: 60_000, payCurrency: "EUR" })[1]).toMatchObject({
    salaryMin: 5000,
    salaryPeriod: "monthly",
  });
});

test("the longest wish of all is still a plan of a few hundred searches, and what it leaves out is looked at here", async () => {
  const words = (what: string) => Array.from({ length: 8 }, (_, at) => `${what} ${at}`);
  const everything = wish({
    titles: words("Nurse"),
    places: words("Town"),
    workplace: ["remote", "hybrid"],
    field: ["data", "engineering"],
    level: ["entry", "mid"],
    employment: ["contract", "part_time"],
    company: ["Harborlight", "Kiefernwerk"],
    payFrom: 50_000,
  });
  const plan = planOf(everything);
  expect(plan.length).toBeLessThanOrEqual(300);
  expect(plan.every(({ query }) => query.salaryMin)).toBe(true);
  const job = inventedJob({
    listingId: "one",
    roleFamily: "DATA",
    jobType: "ENTRY_LEVEL",
    employmentType: "CONTRACT",
  });
  expect(fits(job, everything)).toBe(true);
  for (const other of [
    { roleFamily: "SALES" },
    { roleFamily: null },
    { jobType: "EXPERIENCED" },
    { employmentType: "FULL_TIME" },
    { employmentType: null },
    { companyName: "Paper Lantern" },
  ] as const) {
    expect(fits({ ...job, ...other }, everything)).toBe(false);
  }
});

test("filters hold for every job that is shown, whatever page it is on", async () => {
  const { api, service } = await signedInPerson();
  service.jobs = [
    ...many(30, "Nurse", { jobType: "ENTRY_LEVEL", workplaceType: "HYBRID" }),
    ...many(30, "Night Nurse", { jobType: "EXPERIENCED" }),
    ...many(3, "Head Nurse", { jobType: "ENTRY_LEVEL", workplaceType: "REMOTE" }),
  ];
  const search = { title: ["Nurse"], place: ["Austin, TX"], level: ["entry" as const], limit: 20 };
  const found: string[] = [];
  let page = await api.searchJobs({ ...search, workplace: ["remote", "hybrid"] });
  for (; ; page = await api.searchJobs({ cursor: page.nextCursor, limit: 20 })) {
    found.push(...ids(page));
    if (!page.nextCursor) break;
  }
  expect(found.toSorted()).toEqual(
    [...many(30, "Nurse"), ...many(3, "Head Nurse")].map(({ listingId }) => listingId).toSorted(),
  );
});

test("companies are left out by whole words, and so are those that say no to a visa", async () => {
  const { api, service } = await signedInPerson();
  const filings = { hasFilings: true, certifiedLcaCount: 3, latestFiscalYear: 2026 };
  service.jobs = [
    inventedJob({ listingId: "yes", companyName: "Metalworks", employerH1b: filings }),
    inventedJob({ listingId: "no", companyName: "Paper Lantern", employerH1b: filings, sponsorship: "NO_SPONSORSHIP" }),
    inventedJob({ listingId: "never", companyName: "Tidewater" }),
    inventedJob({ listingId: "not_there", companyName: "Meta Systems", employerH1b: filings }),
  ];
  const title = ["Backend Engineer"];
  expect(ids(await api.searchJobs({ title, visa: true, excludeCompany: ["meta"] }))).toEqual(["yes"]);
  expect(ids(await api.searchJobs({ title, company: ["lantern", "tide"] })).toSorted()).toEqual(["never", "no"]);
});

test("a search that began before there were filters goes on", async () => {
  const { api, service, person } = await signedInPerson();
  service.jobs = many(3, "Nurse");
  const wish = { titles: ["Nurse"], places: [], exclude: [], remote: false, postedWithinDays: 14, sort: "relevance" };
  const plain = deflateRawSync(JSON.stringify({ wish, open: [], next: 0, seen: "" }));
  const cursor = seal("jobs-cursor", person.id, plain).toString("base64url");
  expect(ids(await api.searchJobs({ cursor }))).toHaveLength(3);
});

test("a job in the words a person reads", async () => {
  const { api, service } = await signedInPerson();
  const before = service.jobs;
  const { jobs, nextCursor, unknownPlaces } = await api.searchJobs({ title: ["backend engineer"], place: ["Austin"] });
  expect(jobs).toEqual([
    {
      listingId: "job_austin",
      title: "Backend Engineer",
      company: "Harborlight",
      logo: "https://logos.context.dev/?publicClientId=logos_test&domain=harborlight.example.com&type=icon&theme=light",
      locations: ["Austin, TX"],
      workplace: "onsite",
      employment: "Full-time",
      salary: "$120k to $150k a year",
      postedAt: service.jobs[0]?.postedAt as string,
      url: "https://jobs.example.com/job_austin",
      application: null,
      score: null,
    },
  ]);
  expect([nextCursor, unknownPlaces]).toEqual([null, []]);
  service.jobs = many(1, "Nurse").map((one) => ({ ...one, companyDomain: null }));
  expect((await api.searchJobs({ title: ["nurse"] })).jobs.map(({ logo }) => logo)).toEqual([null]);
  service.jobs = before;
  const job = await api.job("job_austin");
  expect(job.description).toBe("You will build the services our customers use every day.\n\n- Go or Python");
  expect(job.tailoredResume).toBeNull();
  await expect(api.job("job_nowhere")).rejects.toMatchObject({ status: 404, code: "job_not_found" });
});

test("with no wish given, the saved one is used", async () => {
  const { api, service } = await signedInPerson();
  await api.updateProfile({ search: { titles: ["Data Analyst"], postedWithinDays: 7 } });
  expect(ids(await api.searchJobs({}))).toEqual(["job_data"]);
  expect(searches(service)).toMatchObject([{ q: "Data Analyst", postedWithinDays: 7 }]);
});

test("what the person applied to is marked, unless it failed, and so is how well it fits", async () => {
  const { api, service } = await readyPerson();
  const { results } = await api.apply({
    requestId: randomUUID(),
    jobs: [{ listingId: "job_austin" }, { listingId: "job_data" }],
  });
  const failed = (await db().query("SELECT id, sent_id FROM applications WHERE listing_id = 'job_data'")).rows[0];
  await db().query("UPDATE applications SET status = 'FAILED', blocks_job = false WHERE id = $1", [failed.id]);
  const scores = spyOn(ai, "scoresFor").mockResolvedValue(new Map([["job_data", { value: 4, reason: "Close." }]]));
  const { jobs } = await api.searchJobs({ title: ["engineer", "analyst"], place: ["Austin"] });
  scores.mockRestore();
  const job = (id: string) => jobs.find(({ listingId }) => listingId === id);
  expect(job("job_austin")?.application).toEqual({
    applicationId: results[0]?.application?.applicationId as string,
    status: "sending",
  });
  expect(job("job_data")).toMatchObject({ application: null, score: { value: 4 } });
  expect(searches(service)).toHaveLength(2);
});

test("two searches share a page, best of each first, and nothing comes twice", async () => {
  const { api, service } = await signedInPerson();
  const both = inventedJob({ listingId: "both", title: "Nurse Teacher", postedAt: days(0) });
  const repost = { ...both, listingId: "repost", postedAt: days(1) };
  service.jobs = [both, repost, ...many(3, "Nurse"), ...many(3, "Teacher")];
  const { jobs, nextCursor } = await api.searchJobs({ title: ["Nurse", "Teacher"] });
  expect(ids({ jobs })).toEqual(["both", "Nurse-0", "Teacher-0", "Nurse-1", "Teacher-1", "Nurse-2", "Teacher-2"]);
  expect(nextCursor).toBeNull();
});

test("newest first when asked", async () => {
  const { api, service } = await signedInPerson();
  service.jobs = [
    inventedJob({ listingId: "old", title: "Nurse", companyName: "A", postedAt: days(3) }),
    inventedJob({ listingId: "new", title: "Teacher", companyName: "B", postedAt: days(1) }),
    inventedJob({ listingId: "middle", title: "Nurse", companyName: "C", postedAt: days(2) }),
  ];
  expect(ids(await api.searchJobs({ title: ["Nurse", "Teacher"], sort: "newest" }))).toEqual(["new", "middle", "old"]);
});

test("unwanted titles are left out by whole words", async () => {
  const { api, service } = await signedInPerson();
  service.jobs = ["Senior Auditor", "Internal Auditor", "Auditor (Intern)", "Auditor, C++"].map((title) =>
    inventedJob({ listingId: title, title }),
  );
  const page = await api.searchJobs({ title: ["auditor"], exclude: ["senior", "intern", "c++"] });
  expect(ids(page)).toEqual(["Internal Auditor"]);
});

test("page after page shows every job once, with a cursor alone", async () => {
  const { api, service } = await signedInPerson();
  service.jobs = [...many(70, "Nurse"), ...many(30, "Teacher"), ...many(9, "Nurse Teacher")];
  const seen: string[] = [];
  let cursor: string | undefined;
  let pages = 0;
  do {
    const page = await api.searchJobs(cursor ? { cursor } : { title: ["Nurse", "Teacher"], limit: 20 });
    expect(page.jobs.length).toBeLessThanOrEqual(50);
    seen.push(...ids(page));
    cursor = page.nextCursor ?? undefined;
  } while (cursor && ++pages < 20);
  expect(cursor).toBeUndefined();
  expect(new Set(seen).size).toBe(seen.length);
  expect(seen).toHaveLength(109);
});

test("one call never costs more than four searches, and later pages get to every combination", async () => {
  const { api, service } = await signedInPerson();
  const titles = ["One", "Two", "Three", "Four"];
  const place = ["Berlin", "Austin", "Boston"];
  service.jobs = titles.map((title) => inventedJob({ listingId: title, title, cities: ["Boston"], countries: ["US"] }));
  const found: string[] = [];
  let page = await api.searchJobs({ title: titles, place });
  expect(searches(service)).toHaveLength(4);
  found.push(...ids(page));
  while (page.nextCursor) {
    const before = searches(service).length;
    page = await api.searchJobs({ cursor: page.nextCursor });
    expect(searches(service).length - before).toBeLessThanOrEqual(4);
    found.push(...ids(page));
  }
  expect(found.sort()).toEqual(titles.toSorted());
  expect(searches(service)).toHaveLength(12);
});

test("a cursor opens only for its owner, and a page size of one still moves on", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.roe@example.com");
  jane.service.jobs = many(3, "Nurse");
  const { jobs, nextCursor } = await jane.api.searchJobs({ title: ["Nurse", "Teacher"], limit: 1 });
  expect(jobs).toHaveLength(1);
  const cursor = nextCursor as string;
  expect((await jane.api.searchJobs({ cursor, limit: 1 })).jobs).toHaveLength(1);
  for (const [api, wrong] of [
    [john.api, cursor],
    [jane.api, "made-up"],
  ] as const) {
    await expect(api.searchJobs({ cursor: wrong })).rejects.toMatchObject({ status: 400, code: "invalid_cursor" });
  }
  jane.service.next("searchJobs", refusal(400, "invalid_cursor"));
  await expect(jane.api.searchJobs({ cursor })).rejects.toMatchObject({ status: 400, code: "invalid_cursor" });
});

test("even the longest wish fits its cursor", async () => {
  const { api, service } = await signedInPerson();
  const words = (count: number, length: number) =>
    Array.from({ length: count }, () =>
      Array.from({ length: 4 }, () => randomUUID())
        .join("")
        .slice(0, length),
    );
  service.jobs = many(700, "Nurse");
  let page = await api.searchJobs({ title: ["Nurse", ...words(7, 120)], exclude: words(20, 60), limit: 100 });
  let pages = 1;
  for (; page.nextCursor; pages++) {
    expect(page.nextCursor.length).toBeLessThanOrEqual(4000);
    await db().query("DELETE FROM rate_limits"); // a minute later
    page = await api.searchJobs({ cursor: page.nextCursor, limit: 100 });
  }
  expect(pages).toBeGreaterThan(3);
});

test("a place nobody knows is tried as a city, and named when nothing is there", async () => {
  const { api, service } = await signedInPerson();
  service.jobs.push(inventedJob({ listingId: "small", cities: ["Smallville"], countries: ["US"] }));
  const page = await api.searchJobs({ title: ["engineer"], place: ["Smallville", "Blorptown", "Austin"] });
  expect(ids(page)).toContain("small");
  expect(page.unknownPlaces).toEqual(["Blorptown"]);
});

test("one search that fails does not spoil the others, and is tried again on the next page", async () => {
  const { api, service } = await signedInPerson();
  service.jobs = [...many(2, "Nurse"), ...many(2, "Teacher")];
  service.next("searchJobs", "lost_before");
  const page = await api.searchJobs({ title: ["Nurse", "Teacher"] });
  expect(page.jobs).toHaveLength(2);
  expect(page.nextCursor).not.toBeNull();
  const next = await api.searchJobs({ cursor: page.nextCursor as string });
  expect([...ids(page), ...ids(next)].sort()).toEqual(["Nurse-0", "Nurse-1", "Teacher-0", "Teacher-1"]);
  await db().query("TRUNCATE catalog");
  service.next("searchJobs", "lost_before", "lost_before");
  const none = api.searchJobs({ title: ["Nurse", "Teacher"] });
  await expect(none).rejects.toMatchObject({ status: 503, code: "unavailable" });
});

test("a page that was asked for already is not asked for twice in ten minutes, whoever asks", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.roe@example.com");
  jane.service.jobs = many(30, "Nurse");
  const wish = { title: ["Nurse"], limit: 20 };
  const first = await jane.api.searchJobs(wish);
  const second = await john.api.searchJobs(wish);
  expect(ids(second)).toEqual(ids(first));
  expect(ids(await jane.api.searchJobs({ cursor: first.nextCursor as string }))).toHaveLength(10);
  expect(ids(await john.api.searchJobs({ cursor: second.nextCursor as string }))).toHaveLength(10);
  expect([searches(jane.service).length, searches(john.service).length]).toEqual([2, 0]);
  await jane.api.searchJobs({ ...wish, limit: 19 });
  expect(searches(jane.service)).toHaveLength(3);
  const { rows } = await db().query("SELECT key FROM catalog");
  expect(rows.some(({ key }) => key.includes("Nurse"))).toBe(false);
  await db().query("UPDATE catalog SET ends_at = now()");
  await jane.api.searchJobs(wish);
  expect(searches(jane.service)).toHaveLength(4);
});

test("a search that failed is not kept", async () => {
  const { api, service } = await signedInPerson();
  service.next("searchJobs", refusal(500, "internal_error"));
  await expect(api.searchJobs({ title: ["engineer"] })).rejects.toMatchObject({ status: 503, code: "unavailable" });
  expect((await api.searchJobs({ title: ["engineer"] })).jobs).not.toEqual([]);
});

test("too many searches by everyone together, and trouble with our own account, are told apart", async () => {
  const { api, service } = await signedInPerson();
  service.next("searchJobs", refusal(429, "rate_limited", { retryAfter: 12 }));
  await expect(api.searchJobs({ title: ["Nurse"] })).rejects.toMatchObject({
    status: 429,
    code: "rate_limited",
    message: "Too many searches at once. Try again in a minute.",
    extra: { retryAfterSeconds: 12 },
  });
  const ours = { status: 503, code: "unavailable", message: "AIHawk cannot do this right now. Try again later." };
  service.next("searchJobs", refusal(429, "jobs_quota_exceeded"));
  await expect(api.searchJobs({ title: ["Nurse"] })).rejects.toMatchObject(ours);
  service.next("job", refusal(402, "out_of_credits"));
  await expect(api.job("job_austin")).rejects.toMatchObject(ours);
});

test("one person has 30 searches a minute, and what was kept from someone else costs none", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.roe@example.com");
  await db().query("INSERT INTO rate_limits VALUES ($1, 18, now() + interval '20 seconds')", [
    `search:${jane.person.id}`,
  ]);
  const wishes = Array.from({ length: 5 }, (_, at) => ({ title: ["a", "b", "c", "d"].map((one) => `${one}${at}`) }));
  for (const wish of wishes.slice(0, 3)) await jane.api.searchJobs(wish);
  await expect(jane.api.searchJobs(wishes[3] ?? {})).rejects.toMatchObject({
    status: 429,
    code: "rate_limited",
    message: expect.stringMatching(/^You searched a lot in a short time\. Try again in \d+ seconds\.$/),
  });
  expect(searches(jane.service)).toHaveLength(12);
  await jane.api.searchJobs(wishes[0] ?? {});
  await john.api.searchJobs(wishes[3] ?? {});
  for (const wish of wishes) await john.api.searchJobs(wish);
  expect(searches(john.service)).toHaveLength(8);
});

test("a page whose last searches are over the limit shows what the first ones found", async () => {
  const { api, service, person } = await signedInPerson();
  service.jobs = [...many(2, "Nurse"), ...many(2, "Teacher")];
  await db().query("INSERT INTO rate_limits VALUES ($1, 29, now() + interval '20 seconds')", [`search:${person.id}`]);
  const page = await api.searchJobs({ title: ["Nurse", "Teacher"] });
  expect(page.jobs).toHaveLength(2);
  await db().query("DELETE FROM rate_limits");
  const next = await api.searchJobs({ cursor: page.nextCursor as string });
  expect(new Set([...ids(page), ...ids(next)]).size).toBe(4);
});

test("a job is asked for once in ten minutes, and one person opens 40 others in a minute", async () => {
  const jane = await signedInPerson();
  const john = await signedInPerson("john.roe@example.com");
  await jane.api.job("job_austin");
  await jane.api.job("job_austin");
  await john.api.job("job_austin");
  expect([jane.service.made("job"), john.service.made("job")]).toEqual([["job_austin"], []]);
  await db().query("UPDATE rate_limits SET count = 40 WHERE key = $1", [`job:${jane.person.id}`]);
  await expect(jane.api.job("job_data")).rejects.toMatchObject({ status: 429, code: "rate_limited" });
  await jane.api.job("job_austin");
  await john.api.job("job_data");
});
