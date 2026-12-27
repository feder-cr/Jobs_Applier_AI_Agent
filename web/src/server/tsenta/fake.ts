// The API in memory, for tests. It keeps the rules its documentation states, and a test moves it along by hand: it fills
// in forms, asks questions, sends or fails applications, brings mail, refuses calls and loses answers.
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";
import {
  APIConnectionError,
  APIError,
  type ApplicationAccepted,
  type ApplicationBody,
  type ApplicationEvent,
  type CatalogJobDetail,
  type CatalogJobsQuery,
  type FailureReason,
  type InboxMessageDetail,
  type MailPage,
  type Question,
  type Review,
  type ReviewField,
  type Service,
  type SubmissionProof,
  unansweredFields,
} from "./client";

/**
 * `lost_before`: the call never arrived. `lost_after`: it was made, and its answer never came back. A promise: it was
 * made, and its answer comes once that is done.
 */
type Mishap = APIError | "lost_before" | "lost_after" | Promise<unknown>;

interface FakeApplication {
  body: ApplicationBody;
  idempotencyKey: string;
  jobKey: string;
  event: ApplicationEvent;
}

const DAY = 24 * 60 * 60 * 1000;
const WEEK = 7 * DAY;

/** An answer that is an error, as the SDK throws it. */
export function refusal(
  status: number,
  code: string,
  more: { missingFields?: string[]; retryAfter?: number } = {},
): APIError {
  const { missingFields = null, retryAfter = null } = more;
  return new APIError({
    status,
    code,
    message: `Refused: ${code}`,
    body: { code, message: `Refused: ${code}`, ...(missingFields && { missingFields }) },
    headers: new Headers(),
    missingFields,
    retryAfter,
    requestId: "req_fake",
    rule: null,
  });
}

/** What was asked, and what goes wrong on the way. */
class Line<Call extends string> {
  /** Every call that arrived, in order. */
  calls: { call: Call; input: unknown }[] = [];
  #mishaps = new Map<Call, Mishap[]>();

  /** What happens to the next call of this kind. Several wait in line. */
  next(call: Call, ...mishaps: Mishap[]): void {
    this.#mishaps.set(call, [...(this.#mishaps.get(call) ?? []), ...mishaps]);
  }

  made(call: Call): unknown[] {
    return this.calls.filter((made) => made.call === call).map(({ input }) => input);
  }

  protected async answered<T>(call: Call, input: unknown, work: () => T): Promise<T> {
    const mishap = this.#mishaps.get(call)?.shift();
    if (mishap === "lost_before") throw new APIConnectionError("The connection was refused.");
    this.calls.push({ call, input: structuredClone(input) });
    if (mishap instanceof APIError) throw mishap;
    const answer = structuredClone(work()); // a copy: nobody outside may change what is in here
    if (mishap === "lost_after") throw new APIConnectionError("The connection was reset.");
    await mishap;
    return answer;
  }
}

/** The mail of everyone, in one list. */
export class FakeMail extends Line<"mail"> {
  kept: InboxMessageDetail[] = [];

  read = (cursor: string | null): Promise<MailPage> =>
    this.answered("mail", cursor, () => {
      const from = Number(cursor ?? 0);
      const until = Math.min(this.kept.length, from + 100);
      const messages = this.kept
        .slice(from, until)
        .map(({ cc, replyTo, text, html, ...listed }) => ({ ...listed, personId: listed.externalUserId }));
      return { messages, nextCursor: String(until), hasMore: until < this.kept.length };
    });
}

/** What the API does for one person. */
export class FakeService extends Line<keyof Service> implements Service {
  /** What is in the jobs database. A test changes it as it likes. */
  jobs: CatalogJobDetail[] = inventedJobs();
  /** Listings whose form cannot be shown before it is sent, and listings that closed since they were found. */
  notReviewable = new Set<string>();
  closed = new Set<string>();

  #applications = new Map<string, FakeApplication>();
  #address: string | null = null;
  #cursors = new Map<string, { filters: string; from: number }>();
  #clock = Date.now();

  constructor(
    readonly personId: string = randomUUID(),
    readonly mail = new FakeMail(),
  ) {
    super();
  }

  // ---------------------------------------------------------------- what a test does to it

  /** The form is filled in and waits. Called again, it is another form, as after an approval or a change by the employer. */
  askReview(applicationId: string, fields: ReviewField[] = inventedForm()): Review {
    const review = { reviewId: randomUUID(), fields, expiresAt: new Date(this.#now() + WEEK).toISOString() };
    this.#move(applicationId, { status: "NEEDS_REVIEW", review });
    return review;
  }

  askQuestions(applicationId: string, questions: Question[]): void {
    this.#move(applicationId, { status: "NEEDS_ANSWERS", questions });
  }

  submit(applicationId: string, proof: SubmissionProof = "confirmation_page"): void {
    const fields = this.#application(applicationId).event.review?.fields ?? [];
    this.#move(applicationId, {
      status: "SUBMITTED",
      submission: { proof, submittedAt: new Date(this.#clock).toISOString() },
      submittedForm: { fields },
    });
  }

  fail(applicationId: string, reason: FailureReason, retryable = false): void {
    this.#move(applicationId, {
      status: "FAILED",
      failureReason: reason,
      failure: { reason, message: `It failed: ${reason}.`, retryable },
      refunded: true,
    });
  }

  receive(mail: Partial<InboxMessageDetail> = {}): InboxMessageDetail {
    const message: InboxMessageDetail = {
      messageId: randomUUID(),
      externalUserId: this.personId,
      to: this.#address ?? "",
      from: "jobs@harborlight.example.com",
      fromName: "Harborlight",
      subject: "We have your application",
      snippet: "Thank you for applying.",
      verification: false,
      attachments: [],
      receivedAt: new Date(this.#now()).toISOString(),
      cc: [],
      replyTo: null,
      text: "Thank you for applying.",
      html: null,
      ...mail,
    };
    this.mail.kept.push(message);
    return message;
  }

  // ---------------------------------------------------------------- what the server calls

  searchJobs: Service["searchJobs"] = (query) =>
    this.answered("searchJobs", query, () => {
      const { cursor, limit = 25, ...asked } = query;
      if (asked.salaryMin !== undefined && !(asked.salaryCurrency && asked.salaryPeriod)) {
        throw refusal(400, "invalid_input");
      }
      if (!["q", "roleFamily", "jobType", "state", "city", "companyName"].some((name) => name in asked)) {
        throw refusal(400, "invalid_input");
      }
      const filters = JSON.stringify(asked);
      const place = cursor ? this.#cursors.get(cursor) : { filters, from: 0 };
      if (place?.filters !== filters) throw refusal(400, "invalid_cursor");
      const found = this.jobs.filter((job) => matches(job, asked));
      if (asked.sort === "newest" || !asked.q) found.sort((a, b) => b.postedAt.localeCompare(a.postedAt));
      const jobs = found.slice(place.from, place.from + limit);
      const hasMore = found.length > place.from + limit;
      const nextCursor = hasMore ? randomUUID() : null;
      if (nextCursor) this.#cursors.set(nextCursor, { filters, from: place.from + limit });
      return { jobs, pagination: { limit, hasMore, nextCursor } };
    });

  job: Service["job"] = (listingId) =>
    this.answered("job", listingId, () => {
      const job = this.jobs.find((known) => known.listingId === listingId);
      if (!job || this.closed.has(listingId)) throw refusal(404, "job_not_found");
      return job;
    });

  apply: Service["apply"] = (body, ids) =>
    this.answered("apply", { body, ids }, (): ApplicationAccepted => {
      const { idempotencyKey } = ids;
      for (const [applicationId, earlier] of this.#applications) {
        if (earlier.idempotencyKey !== idempotencyKey) continue;
        if (JSON.stringify(earlier.body) !== JSON.stringify(body)) throw refusal(409, "idempotency_conflict");
        return { applicationId, status: "QUEUED" }; // whatever has become of it since
      }
      const { listingId, jobUrl } = body;
      if (!listingId === !jobUrl) throw refusal(400, "invalid_input");
      if (listingId && this.closed.has(listingId)) throw refusal(410, "job_closed");
      const job = this.jobs.find((known) => (listingId ? known.listingId === listingId : known.url === jobUrl));
      if (listingId && !job?.canApply) throw refusal(422, "unsupported_listing");
      if (body.reviewBeforeSubmit && job && this.notReviewable.has(job.listingId)) {
        throw refusal(422, "review_unsupported");
      }
      const missing = (["firstName", "lastName", "email", "phone"] as const).filter((name) => !body.candidate[name]);
      if (missing.length > 0) throw refusal(422, "missing_fields", { missingFields: missing });
      const jobKey = job?.url ?? jobUrl ?? "";
      if ([...this.#applications.values()].some((other) => other.jobKey === jobKey && stands(other.event))) {
        throw refusal(409, "already_applied");
      }
      const applicationId = `app_${randomUUID()}`;
      const event: ApplicationEvent = {
        eventId: randomUUID(),
        applicationId,
        externalUserId: `${this.personId}.me`,
        ...(job && { listingId: job.listingId }),
        jobUrl: job?.url ?? jobUrl,
        ...(body.reviewBeforeSubmit && { reviewBeforeSubmit: true as const }),
        status: "QUEUED",
        failureReason: null,
        refunded: false,
        occurredAt: new Date(this.#now()).toISOString(),
      };
      this.#applications.set(applicationId, { body, idempotencyKey, jobKey, event });
      return { applicationId, status: "QUEUED", listingId: job?.listingId, jobUrl: event.jobUrl };
    });

  application: Service["application"] = (applicationId) =>
    this.answered("application", applicationId, () => this.#application(applicationId).event);

  answer: Service["answer"] = (applicationId, answers) =>
    this.answered("answer", { applicationId, answers }, () => {
      const { event } = this.#application(applicationId);
      if (event.status !== "NEEDS_ANSWERS") throw refusal(409, "not_awaiting_answers");
      const questions = event.questions ?? [];
      const given = new Map(answers.map(({ questionId, value }) => [questionId, value]));
      const missingFields = questions.map(({ questionId }) => questionId).filter((id) => !given.has(id));
      if (missingFields.length > 0) throw refusal(422, "missing_fields", { missingFields });
      const wrong = [...given].filter(([id, value]) => {
        const question = questions.find(({ questionId }) => questionId === id);
        return !question || (question.options && ![value].flat().every((one) => question.options?.includes(one)));
      });
      if (wrong.length > 0) throw refusal(422, "invalid_answer", { missingFields: wrong.map(([id]) => id) });
      this.#move(applicationId, { status: "SUBMITTING" });
      return { applicationId, status: "SUBMITTING" as const };
    });

  review: Service["review"] = (applicationId, decision) =>
    this.answered("review", { applicationId, ...decision }, () => {
      const { event } = this.#application(applicationId);
      if (event.status !== "NEEDS_REVIEW" || !event.review) throw refusal(409, "not_awaiting_review");
      if (event.review.reviewId !== decision.reviewId) throw refusal(409, "review_outdated");
      if (decision.decision === "reject") {
        this.fail(applicationId, "review_rejected");
        return { applicationId, status: "FAILED" as const };
      }
      const edits = decision.edits ?? [];
      const fields = new Map(event.review.fields.map((field) => [field.fieldId, field]));
      const wrong = edits.filter(({ fieldId, value }) => {
        const field = fields.get(fieldId);
        if (!field?.editable) return !(field?.removable && value === null);
        const allowed = field.options?.map((option) => option.value);
        return allowed && value !== null && ![value].flat().every((one) => allowed.includes(String(one)));
      });
      if (wrong.length > 0) {
        throw refusal(422, "invalid_edit", { missingFields: wrong.map(({ fieldId }) => fieldId) });
      }
      const missingFields = unansweredFields(event.review, edits).map(({ fieldId }) => fieldId);
      if (missingFields.length > 0) throw refusal(422, "missing_fields", { missingFields });
      this.#move(applicationId, { status: "SUBMITTING" });
      return { applicationId, status: "SUBMITTING" as const };
    });

  createInbox: Service["createInbox"] = (name) =>
    this.answered("createInbox", name, () => {
      this.#address ??= `${(name.firstName ?? "person").toLowerCase()}@inbox.example.com`;
      return this.#address;
    });

  message: Service["message"] = (messageId) =>
    this.answered("message", messageId, () => {
      const theirs = this.mail.kept.filter(({ externalUserId }) => externalUserId === this.personId);
      const message = theirs.find((known) => known.messageId === messageId);
      if (!message) throw refusal(404, "message_not_found");
      return message;
    });

  deleteMember: Service["deleteMember"] = () =>
    this.answered("deleteMember", null, () => {
      this.#applications.clear();
      this.mail.kept = this.mail.kept.filter(({ externalUserId }) => externalUserId !== this.personId);
      this.#address = null;
    });

  // ----------------------------------------------------------------

  /** Always later than the last time, so events have one order. */
  #now(): number {
    this.#clock = Math.max(this.#clock + 1, Date.now());
    return this.#clock;
  }

  #application(applicationId: string): FakeApplication {
    const application = this.#applications.get(applicationId);
    if (!application) throw refusal(404, "application_not_found");
    return application;
  }

  #move(applicationId: string, to: Partial<ApplicationEvent> & Pick<ApplicationEvent, "status">): void {
    const application = this.#application(applicationId);
    const { listingId, jobUrl, reviewBeforeSubmit } = application.event;
    application.event = {
      eventId: randomUUID(),
      applicationId,
      externalUserId: `${this.personId}.me`,
      ...(listingId && { listingId }),
      ...(jobUrl && { jobUrl }),
      ...(reviewBeforeSubmit && { reviewBeforeSubmit }),
      failureReason: null,
      refunded: false,
      occurredAt: new Date(this.#now()).toISOString(),
      ...to,
    };
  }
}

/** Whether an application still stands in the way of another one for the same job. */
function stands({ status, failure }: ApplicationEvent): boolean {
  return status !== "FAILED" || failure?.reason === "outcome_unconfirmed";
}

function matches(job: CatalogJobDetail, query: CatalogJobsQuery): boolean {
  const { q, country, state, city, companyName, canApply, postedWithinDays = 7 } = query;
  const { salaryMin = 0, salaryCurrency, salaryPeriod, employerH1b, excludeClearance, excludeCitizenOnly } = query;
  // As there: these hold the very words of the listing.
  const same = ["workplaceType", "jobType", "employmentType", "roleFamily"] as const;
  const title = job.title.toLowerCase();
  return (
    (!q ||
      q
        .toLowerCase()
        .split(/\s+/)
        .every((word) => title.includes(word))) &&
    (!country || job.countries.includes(country)) &&
    (!state || job.states.includes(state)) &&
    (!city || job.cities.some((known) => known.toLowerCase() === city.toLowerCase())) &&
    same.every((name) => query[name] === undefined || job[name] === query[name]) &&
    (!salaryMin ||
      (job.salaryCurrency === salaryCurrency &&
        job.salaryPeriod === salaryPeriod &&
        (job.salaryMax ?? job.salaryMin ?? 0) >= salaryMin)) &&
    (employerH1b === undefined || job.employerH1b?.hasFilings === employerH1b) &&
    !(excludeClearance && job.clearanceRequired) &&
    !(excludeCitizenOnly && job.citizenOnly) &&
    (!companyName || job.companyName.toLowerCase().includes(companyName.toLowerCase())) &&
    (canApply === undefined || job.canApply === canApply) &&
    Date.parse(job.postedAt) >= Date.now() - postedWithinDays * DAY
  );
}

/** A form with one of each thing that matters: filled in, locked, an upload to leave out, and an open question. */
export function inventedForm(): ReviewField[] {
  const field = { required: true, editable: true, needsAnswer: false };
  return [
    { ...field, fieldId: "first_name", label: "First name", kind: "text", value: "Jane" },
    { ...field, fieldId: "email", label: "Email", kind: "email", value: "jane.doe@example.com", editable: false },
    {
      ...field,
      fieldId: "resume",
      label: "Resume",
      kind: "file",
      value: null,
      fileName: "Jane-Doe.pdf",
      editable: false,
    },
    {
      ...field,
      fieldId: "portfolio",
      label: "Portfolio",
      kind: "file",
      value: null,
      fileName: "portfolio.pdf",
      required: false,
      editable: false,
      removable: true,
    },
    {
      ...field,
      fieldId: "weekends",
      label: "Can you work on weekends?",
      section: "Questions",
      kind: "radio",
      value: null,
      needsAnswer: true,
      options: [
        { label: "Yes", value: "1" },
        { label: "No", value: "0" },
      ],
    },
  ];
}

export function inventedJob(job: Partial<CatalogJobDetail> & Pick<CatalogJobDetail, "listingId">): CatalogJobDetail {
  const postedAt = job.postedAt ?? new Date(Date.now() - DAY).toISOString();
  return {
    url: `https://jobs.example.com/${job.listingId}`,
    title: "Backend Engineer",
    companyName: "Harborlight",
    companyDomain: "harborlight.example.com",
    jobType: "MID_LEVEL",
    seniorityLevel: null,
    workplaceType: "ONSITE",
    employmentType: "FULL_TIME",
    roleFamily: "SOFTWARE_ENGINEERING",
    locations: ["Austin, TX"],
    cities: ["Austin"],
    states: ["TX"],
    countries: ["US"],
    sponsorship: null,
    employerH1b: null,
    salaryMin: null,
    salaryMax: null,
    salaryCurrency: null,
    salaryPeriod: null,
    postedAt,
    createdAt: postedAt,
    updatedAt: postedAt,
    ats: null,
    canApply: true,
    clearanceRequired: false,
    citizenOnly: false,
    description: "<p>You will build the services our customers use every day.</p><ul><li>Go or Python</li></ul>",
    jobSummary: null,
    coreResponsibilities: [],
    qualificationsMustHave: [],
    qualificationsPreferred: [],
    skillTags: [],
    ...job,
  };
}

function inventedJobs(): CatalogJobDetail[] {
  const berlin = { locations: ["Berlin, Germany"], cities: ["Berlin"], states: ["BE"], countries: ["DE"] };
  const remote = { workplaceType: "REMOTE" as const, locations: ["Remote, United States"], cities: [], states: [] };
  const pay = { salaryMin: 120_000, salaryMax: 150_000, salaryCurrency: "USD", salaryPeriod: "yearly" };
  return [
    inventedJob({ listingId: "job_austin", ...pay }),
    inventedJob({ listingId: "job_berlin", companyName: "Kiefernwerk", ...berlin }),
    inventedJob({ listingId: "job_remote", title: "Senior Backend Engineer", companyName: "Paper Lantern", ...remote }),
    inventedJob({ listingId: "job_data", title: "Data Analyst", companyName: "Northbeam Foods", roleFamily: "DATA" }),
    inventedJob({ listingId: "job_closed_door", companyName: "Quarry & Sons", canApply: false }),
    inventedJob({
      listingId: "job_old",
      companyName: "Tidewater",
      postedAt: new Date(Date.now() - 20 * DAY).toISOString(),
    }),
  ];
}

/** Every value the SDK documents for one of its types, so that a test notices a new one. */
export async function documented(type: "FailureReason" | "JobUrlRefusal"): Promise<string[]> {
  const sdk = pathToFileURL(Bun.resolveSync("@tsenta/sdk", import.meta.dir));
  const types = await Bun.file(new URL("../cjs/generated/types.d.ts", sdk)).text();
  const union = new RegExp(`export type ${type} = ([^;]+);`).exec(types)?.[1] ?? "";
  return [...union.matchAll(/"([^"]+)"/g)].map((match) => match[1] as string);
}
