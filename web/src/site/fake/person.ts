import type { PersonApi } from "@/contract/api";
import { ApiError } from "@/contract/errors";
import type {
  Account,
  AnswersInput,
  Application,
  ApplicationDetail,
  ApplicationList,
  ApplicationPage,
  ApplyInput,
  ApplyResult,
  DeviceKey,
  Edit,
  JobDetail,
  JobPage,
  JobSearch,
  MessageDetail,
  PageInput,
  Profile,
  ProfilePatch,
  Purchase,
  PurchaseInput,
  Question,
  Review,
  ReviewDraftInput,
  ReviewField,
} from "@/contract/schema";
import { FREE_APPLICATIONS, PACKS, PRICE_CENTS } from "@/server/offer";
import { FakeAi, inventedScore } from "./ai";
import { type FormOptions, inventedForm } from "./forms";
import { inventedJobs } from "./jobs";
import { ADDRESS, adaRossi, adasMail, emptyProfile, SUGGESTIONS } from "./people";
import { FakeResumes, inventedProposal } from "./resumes";

const SECOND = 1000;
const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const iso = (at: number) => new Date(at).toISOString();
const refuse = (status: number, code: string, message: string, extra = {}) =>
  new ApiError(status, code, message, extra);

/** An application, and what happens to it by itself later. */
interface Kept {
  app: Application;
  next?: { at: number; to: (kept: Kept) => void };
  form?: FormOptions;
  version: number;
  edits: Edit[];
  questions: Question[];
  sentForm?: ReviewField[];
}

const WEEKENDS: Question[] = [
  {
    questionId: "weekends",
    label: "Are you available to work weekends?",
    kind: "yes_no",
    choices: null,
    context: "Two weekends in a quarter, with days off in return.",
  },
  {
    questionId: "german",
    label: "How well do you speak German?",
    kind: "choice",
    choices: ["Not at all", "Basic", "Working level", "Fluent"].map((label) => ({ label, value: label.toLowerCase() })),
    context: null,
  },
  {
    questionId: "project",
    label: "Tell us about something you built that you still use.",
    kind: "text",
    choices: null,
    context: null,
  },
];

export class FakePerson implements PersonApi {
  readonly keyId = "key_website";
  signedOut = false;
  private readonly jobs: JobDetail[];
  private readonly mine: Kept[] = [];
  private readonly bought: Purchase[] = [];
  private devices: DeviceKey[];
  private profileNow: Profile;
  private messages: MessageDetail[] = [];
  private free = FREE_APPLICATIONS;
  private paid = 0;
  /** An address that starts with "nopacks" has one application left, on a site that sells none. */
  private readonly canBuy: boolean;
  private readonly requests = new Map<string, Application>();
  private tailoring: Promise<unknown> = Promise.resolve();
  readonly ai: FakeAi;

  readonly resumes: FakeResumes;

  constructor(readonly email: string) {
    const now = Date.now();
    this.jobs = inventedJobs(now);
    this.resumes = new FakeResumes(this, this.jobs);
    this.canBuy = !email.startsWith("nopacks");
    const isNew = email.startsWith("new");
    const job = (listingId: string) => this.jobs.find((one) => one.listingId === listingId);
    this.ai = new FakeAi(
      {
        score: (listingId, score) => {
          const scored = job(listingId);
          if (scored) scored.score = score ?? inventedScore(scored);
        },
        tailor: (listingId) => {
          this.tailoring = this.resumes
            .draft()
            .then((own) => this.resumes.propose(listingId, inventedProposal(own.document)));
        },
        hasResume: () => this.profileNow.resume !== null,
        draft: (applicationId) => {
          const kept = this.mine.find((one) => one.app.applicationId === applicationId);
          if (!kept) return false;
          const before = this.form(kept).filter((one) => one.draft).length;
          kept.form = { shape: 0, ...kept.form, drafts: true };
          return this.form(kept).filter((one) => one.draft).length > before;
        },
      },
      !isNew,
    );
    this.devices = [
      {
        keyId: this.keyId,
        device: "AIHawk website",
        createdAt: iso(now - 9 * DAY),
        lastUsedAt: iso(now),
        current: true,
      },
    ];
    // An address that starts with "new" is someone who has just signed up. Everyone else is Ada, nine days in.
    if (isNew) {
      this.profileNow = emptyProfile(email);
      this.resumes.forget();
      for (const one of this.jobs) one.score = null; // no AI of theirs has judged any
      return;
    }
    this.profileNow = adaRossi(email, now);
    this.messages = adasMail(now);
    this.devices.push(
      {
        keyId: "key_terminal",
        device: "AIHawk terminal on ada-laptop",
        createdAt: iso(now - 6 * DAY),
        lastUsedAt: iso(now - 5 * HOUR),
        current: false,
      },
      { keyId: "key_claude", device: "Claude (MCP)", createdAt: iso(now - 2 * DAY), lastUsedAt: null, current: false },
    );
    this.free = this.canBuy ? 15 : 1;
    this.seed(now);
    // Ada again, with her free ones used and two packs, one of them partly refunded.
    if (email.startsWith("buyer")) {
      this.free = 0;
      this.paid = 212;
      this.bought.push(
        { ...pack(250, now - 2 * DAY), status: "paid", paidAt: iso(now - 2 * DAY) },
        { ...pack(100, now - 6 * DAY), status: "refunded", takenBack: 60, paidAt: iso(now - 6 * DAY) },
      );
    }
  }

  private seed(now: number) {
    const add = (listing: number, agoHours: number, app: Partial<Application>, more: Partial<Kept> = {}) => {
      const job = this.jobs[listing];
      if (job) this.mine.push({ ...this.fresh(job, now - agoHours * HOUR, app), ...more });
    };
    add(
      1,
      0.6,
      { status: "needs_review", questionCount: 2, reviewExpiresAt: iso(now + 6.9 * DAY) },
      { form: { shape: 0, drafts: true } },
    );
    add(
      4,
      3,
      { status: "needs_review", questionCount: 3, reviewExpiresAt: iso(now + 6.4 * DAY) },
      { form: { shape: 2 } },
    );
    add(
      6,
      148,
      { status: "needs_review", questionCount: 0, reviewExpiresAt: iso(now + 20 * HOUR) },
      { form: { shape: 1, complete: true } },
    );
    add(7, 2, { status: "needs_answers", questionCount: 3, review: false }, { questions: WEEKENDS });
    add(5, 0.05, { status: "sending" }, { next: { at: now + 25 * SECOND, to: (kept) => this.ready(kept, 1) } });
    add(
      12,
      0.02,
      { status: "sending", review: false },
      { next: { at: now + 40 * SECOND, to: (kept) => this.sent(kept) } },
    );
    add(
      9,
      28,
      { status: "sent", sentAt: iso(now - 27 * HOUR), confirmed: true, charged: true },
      { form: { shape: 2, complete: true } },
    );
    add(
      19,
      122,
      { status: "sent", sentAt: iso(now - 121 * HOUR), confirmed: true, charged: true },
      { form: { shape: 0, complete: true } },
    );
    add(
      13,
      80,
      { status: "sent", sentAt: iso(now - 79 * HOUR), confirmed: false, charged: true },
      { form: { shape: 1, complete: true } },
    );
    add(20, 50, { status: "not_confirmed", charged: null, updatedAt: iso(now - 49 * HOUR) });
    add(
      16,
      52,
      failed(
        "site_unavailable",
        "The company’s site stopped answering while the form was being sent.",
        true,
        iso(now - 51 * HOUR),
      ),
    );
    add(
      11,
      75,
      failed("job_closed", "The company closed this job before the application was sent.", false, iso(now - 74 * HOUR)),
    );
    add(21, 100, failed("review_rejected", "You decided not to send this one.", false, iso(now - 99 * HOUR)));
    for (const kept of this.mine) if (kept.app.status === "sent" && kept.form) kept.sentForm = this.form(kept);
  }

  private fresh(job: JobDetail, at: number, app: Partial<Application>): Kept {
    return {
      version: 1,
      edits: [],
      questions: [],
      app: {
        applicationId: `app_${job.listingId.slice(4)}_${this.mine.filter((one) => one.app.listingId === job.listingId).length + 1}`,
        status: "sending",
        listingId: job.listingId,
        title: job.title,
        company: job.company,
        url: job.url,
        createdAt: iso(at),
        updatedAt: iso(at + 40 * SECOND),
        sentAt: null,
        confirmed: null,
        failure: null,
        charged: null,
        questionCount: 0,
        review: true,
        reviewExpiresAt: null,
        ...app,
      },
    };
  }

  private change(kept: Kept, app: Partial<Application>) {
    kept.app = { ...kept.app, ...app, updatedAt: iso(Date.now()) };
  }
  private ready(kept: Kept, shape: number) {
    kept.form = { shape };
    const open = this.form(kept).filter((one) => one.needsAnswer).length;
    this.change(kept, { status: "needs_review", questionCount: open, reviewExpiresAt: iso(Date.now() + 7 * DAY) });
  }
  private sent(kept: Kept) {
    this.change(kept, {
      status: "sent",
      sentAt: iso(Date.now()),
      confirmed: true,
      charged: true,
      questionCount: 0,
      reviewExpiresAt: null,
    });
  }

  /** Moves everything on that is due. Called by every read, so there is no timer to leak. */
  private settle() {
    const now = Date.now();
    this.ai.settle();
    for (const kept of this.mine) {
      const due = kept.next;
      if (due && due.at <= now) {
        kept.next = undefined;
        due.to(kept);
      }
    }
    for (const purchase of this.bought) {
      if (purchase.status === "pending" && now - Date.parse(purchase.createdAt) > 6 * SECOND) {
        purchase.status = "paid";
        purchase.paidAt = iso(now);
        this.paid += purchase.applications;
      }
    }
  }

  private find(applicationId: string): Kept {
    this.settle();
    const kept = this.mine.find((one) => one.app.applicationId === applicationId);
    if (!kept) throw refuse(404, "application_not_found", "There is no application at this address.");
    return kept;
  }
  private jobOf(kept: Kept): JobDetail {
    const job = this.jobs.find((one) => one.listingId === kept.app.listingId);
    if (!job) throw refuse(404, "job_not_found", "This job is gone.");
    return job;
  }
  private withApplication(job: JobDetail): JobDetail {
    const kept = this.mine.findLast((one) => one.app.listingId === job.listingId);
    if (!kept || (kept.app.status === "failed" && kept.app.failure?.reason !== "job_closed")) return job;
    return { ...job, application: { applicationId: kept.app.applicationId, status: kept.app.status } };
  }

  async account(): Promise<Account> {
    this.settle();
    return {
      email: this.email,
      applicationsLeft: { free: this.free, paid: this.paid, total: this.free + this.paid },
      hasBought: this.bought.some((one) => one.status === "paid"),
      priceCents: PRICE_CENTS,
      packs: PACKS,
      packsOnSale: this.canBuy,
      ready: this.profileNow.ready,
    };
  }
  async keys() {
    return this.devices;
  }
  async revokeKey(keyId: string) {
    if (keyId === "current" || keyId === this.keyId) return;
    this.devices = this.devices.filter((one) => one.keyId !== keyId);
  }
  async deleteData() {
    const done = !this.mine.some(({ app }) => app.status === "sending");
    this.profileNow = emptyProfile(this.email);
    this.mine.length = 0;
    this.messages = [];
    this.resumes.forget();
    return { done };
  }

  async profile() {
    return this.profileNow;
  }
  async updateProfile(patch: ProfilePatch) {
    const phone = patch.details?.phone;
    if (phone && phone.replace(/\D/g, "").length < 7) {
      throw refuse(422, "invalid_details", "Check the marked fields.", {
        fields: { "details.phone": "This phone number is too short." },
      });
    }
    this.profileNow = {
      ...this.profileNow,
      details: { ...this.profileNow.details, ...patch.details },
      search: { ...this.profileNow.search, ...patch.search },
    };
    return this.check();
  }
  private check(): Profile {
    const { details, resume } = this.profileNow;
    const complete = Boolean(
      details.firstName && details.lastName && details.email && details.phone && details.postalCode,
    );
    const ready = { resume: resume !== null, details: complete };
    const missing = (["resume", "details"] as const).filter((part) => !ready[part]);
    this.profileNow = { ...this.profileNow, ready: { ...ready, missing } };
    return this.profileNow;
  }
  async putResume({ bytes, fileName }: { bytes: Uint8Array; fileName: string }) {
    if (new TextDecoder().decode(bytes.slice(0, 5)) !== "%PDF-")
      throw refuse(422, "resume_not_pdf", "This file is not a PDF. Save your resume as a PDF and try again.");
    const resume = { fileName, bytes: bytes.length, uploadedAt: iso(Date.now()) };
    const { details, search } = this.profileNow;
    const { titles, ...found } = SUGGESTIONS;
    this.profileNow = {
      ...this.profileNow,
      resume,
      details: {
        ...details,
        firstName: details.firstName || found.firstName,
        lastName: details.lastName || found.lastName,
        phone: details.phone || found.phone,
        linkedin: details.linkedin ?? found.linkedin,
        github: details.github ?? found.github,
      },
      search: { ...search, titles: search.titles.length > 0 ? search.titles : titles },
    };
    this.check();
    this.resumes.pdf = bytes;
    return { resume, suggestions: SUGGESTIONS };
  }
  async getResume() {
    if (!this.profileNow.resume) throw refuse(404, "no_resume", "There is no resume yet.");
    return { bytes: await this.resumes.upload(), fileName: this.profileNow.resume.fileName };
  }
  async deleteResume() {
    this.profileNow = { ...this.profileNow, resume: null };
    this.resumes.forget();
    this.check();
  }
  async searchJobs(asked: JobSearch): Promise<JobPage> {
    this.settle();
    const saved = this.profileNow.search;
    const { limit: _limit, cursor: _cursor, sort: _sort, ...own } = asked;
    const search = Object.keys(own).length === 0 ? { ...saved, title: saved.titles, place: saved.places } : asked;
    const words = (text: string) =>
      text
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter(Boolean);
    const known = ["Atlantis", "Narnia"].map((place) => place.toLowerCase());
    const places = (search.place ?? []).filter((place) => !known.includes(place.toLowerCase()));
    const since = Date.now() - (search.postedWithinDays ?? 30) * DAY;
    const found = this.jobs.filter((job) => {
      const title = words(job.title);
      if (search.title?.length && !search.title.some((wanted) => words(wanted).every((word) => title.includes(word))))
        return false;
      if (search.exclude?.some((word) => title.includes(word.toLowerCase()))) return false;
      const ways = search.workplace ?? [];
      const remote = (search.remote || ways.includes("remote")) && job.workplace === "remote";
      const near = places.some((place) => job.locations.join(" ").toLowerCase().includes(place.toLowerCase()));
      if ((places.length > 0 || search.remote) && !near && !remote) return false;
      if (ways.length > 0 && !(job.workplace && ways.includes(job.workplace))) return false;
      const name = job.company.toLowerCase();
      if (search.company?.length && !search.company.some((one) => name.includes(one.toLowerCase()))) return false;
      if (search.excludeCompany?.some((one) => name.includes(one.toLowerCase()))) return false;
      const level = /senior|staff|principal/i.test(job.title) ? "senior" : /junior/i.test(job.title) ? "entry" : "mid";
      if (search.level?.length && !search.level.includes(level)) return false;
      const employment = job.employment?.toLowerCase().replace("-", "_");
      if (search.employment?.length && !search.employment.some((one) => one === employment)) return false;
      const most = Math.max(0, ...[...(job.salary ?? "").matchAll(/([\d.]+)k/g)].map(([, k]) => Number(k) * 1000));
      if (search.payFrom && most < search.payFrom) return false;
      return Date.parse(job.postedAt ?? "") >= since;
    });
    if (search.sort === "newest") found.sort((a, b) => (b.postedAt ?? "").localeCompare(a.postedAt ?? ""));
    const start = Number(search.cursor ?? 0);
    const end = start + (search.limit ?? 25);
    return {
      jobs: found.slice(start, end).map(({ description: _, tailoredResume: __, ...job }) => {
        const { application } = this.withApplication({ ...job, description: null, tailoredResume: null });
        return { ...job, application };
      }),
      nextCursor: end < found.length ? String(end) : null,
      unknownPlaces: (search.place ?? []).filter((place) => known.includes(place.toLowerCase())),
    };
  }
  async job(listingId: string) {
    await this.tailoring;
    const job = this.jobs.find((one) => one.listingId === listingId);
    if (!job) throw refuse(404, "job_not_found", "This job is no longer listed.");
    return this.withApplication(job);
  }

  async apply({ requestId, jobs, review = true }: ApplyInput): Promise<ApplyResult> {
    const { missing } = this.check().ready;
    if (missing.length > 0)
      throw refuse(409, "profile_incomplete", "A few things are missing before you can apply.", { missing });
    if (this.free + this.paid === 0) throw refuse(402, "no_applications_left", "You have no applications left.");
    const results: ApplyResult["results"] = jobs.map((asked) => {
      const listingId = "listingId" in asked ? asked.listingId : null;
      const jobUrl = "jobUrl" in asked ? asked.jobUrl : null;
      const again = this.requests.get(`${requestId} ${listingId}`);
      if (again) return { ok: true, listingId, jobUrl, application: again };
      const no = (
        code:
          | "already_applied"
          | "job_closed"
          | "not_supported"
          | "not_reviewable"
          | "try_later"
          | "no_applications_left",
        message: string,
      ) => ({ ok: false, listingId, jobUrl, code, message }) as const;
      const job = this.jobs.find((one) => one.listingId === listingId);
      if (!job) return no("not_supported", "AIHawk cannot apply on this company’s site.");
      if (this.withApplication(job).application) return no("already_applied", "You have applied for this job already.");
      if (review && job.company === "Fennel")
        return no("not_reviewable", "This company’s form cannot be shown before it is sent.");
      if (job.company === "Quill and Post") return no("job_closed", "The company has closed this job.");
      if (job.company === "Ostrava Works")
        return no("try_later", "The company’s site is not answering. Try again later.");
      if (this.free + this.paid === 0) return no("no_applications_left", "You have no applications left for this one.");
      if (this.free > 0) this.free -= 1;
      else this.paid -= 1;
      const kept = this.fresh(job, Date.now(), { review, updatedAt: iso(Date.now()) });
      kept.next = {
        at: Date.now() + (6 + (this.mine.length % 5)) * SECOND,
        to: (one) => (review ? this.ready(one, one.version % 3) : this.sent(one)),
      };
      this.mine.push(kept);
      this.profileNow = { ...this.profileNow, mail: { address: ADDRESS } };
      this.requests.set(`${requestId} ${listingId}`, kept.app);
      return { ok: true, listingId, jobUrl, application: kept.app };
    });
    return { results, applicationsLeft: { free: this.free, paid: this.paid, total: this.free + this.paid } };
  }

  async applications({ status, cursor, limit = 50 }: ApplicationList): Promise<ApplicationPage> {
    this.settle();
    const all = this.mine.map((one) => one.app).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
    const count = (...these: Application["status"][]) => all.filter((app) => these.includes(app.status)).length;
    const listed = status ? all.filter((app) => app.status === status) : all;
    const start = Number(cursor ?? 0);
    return {
      applications: listed.slice(start, start + limit),
      nextCursor: start + limit < listed.length ? String(start + limit) : null,
      counts: {
        waiting: count("needs_review", "needs_answers"),
        sending: count("sending"),
        sent: count("sent", "not_confirmed"),
        failed: count("failed"),
      },
    };
  }
  async application(applicationId: string): Promise<ApplicationDetail> {
    const kept = this.find(applicationId);
    const answers = (kept.sentForm ?? []).map((one) => ({
      label: one.label,
      value: one.shown ?? one.fileName ?? inWords(one.value),
    }));
    return { ...kept.app, questions: kept.app.status === "needs_answers" ? kept.questions : [], answers };
  }
  async answer(applicationId: string, { answers }: AnswersInput) {
    const kept = this.find(applicationId);
    if (kept.app.status !== "needs_answers") throw refuse(409, "not_waiting", "These questions were answered already.");
    const empty = kept.questions.find(
      (question) => !answers.find((one) => one.questionId === question.questionId)?.value.length,
    );
    if (empty) throw refuse(422, "invalid_answer", "One question has no answer yet.", { questionId: empty.questionId });
    this.change(kept, { status: "sending", questionCount: 0 });
    kept.next = { at: Date.now() + 6 * SECOND, to: (one) => this.sent(one) };
    return kept.app;
  }

  private form(kept: Kept): ReviewField[] {
    return inventedForm(this.jobOf(kept), this.profileNow, { shape: 0, ...kept.form });
  }
  private waiting(applicationId: string): Kept {
    const kept = this.find(applicationId);
    if (kept.app.status !== "needs_review")
      throw refuse(409, "not_waiting", "There is nothing to review here any more.");
    return kept;
  }
  async review(applicationId: string): Promise<Review> {
    const kept = this.waiting(applicationId);
    const { details, mail, resume } = this.profileNow;
    const tailored = this.jobOf(kept).tailoredResume === "approved";
    return {
      application: kept.app,
      reviewId: `${applicationId}-${kept.version}`,
      fields: this.form(kept),
      sentWithIt: {
        name: `${details.firstName} ${details.lastName}`,
        email: mail.address ?? details.email,
        phone: details.phone,
        place: "10999 Berlin, Germany",
        resumeFileName: tailored ? "Ada-Rossi-Halcyon-Labs.pdf" : (resume?.fileName ?? "resume.pdf"),
        tailored,
      },
      edits: kept.edits,
      expiresAt: kept.app.reviewExpiresAt ?? iso(Date.now() + 7 * DAY),
    };
  }
  async saveReviewDraft(applicationId: string, { edits }: ReviewDraftInput) {
    this.waiting(applicationId).edits = edits;
  }
  private problems(kept: Kept, edits: Edit[]) {
    return this.form(kept).flatMap((one) => {
      const edit = edits.find((made) => made.fieldId === one.fieldId);
      const value = edit ? edit.value : one.needsAnswer ? null : one.value;
      if (one.fieldId === "q_salary" && typeof value === "string" && /[^\d\s.,]/.test(value))
        return [{ fieldId: one.fieldId, message: "This company’s form takes a number only, like 88000." }];
      const empty = value === null || value === "" || (Array.isArray(value) && value.length === 0);
      return empty && (one.needsAnswer || (edit && one.required))
        ? [{ fieldId: one.fieldId, message: "This needs an answer." }]
        : [];
    });
  }
  async approve(applicationId: string, { reviewId, edits }: ReviewDraftInput) {
    const kept = this.waiting(applicationId);
    kept.edits = edits;
    const { company } = this.jobOf(kept);
    if (company === "Tessera" && kept.version === 1) {
      kept.version = 2;
      kept.form = { shape: 0, ...kept.form, changed: true };
      this.change(kept, { questionCount: 4 });
    }
    if (reviewId !== `${applicationId}-${kept.version}`)
      throw refuse(409, "form_changed", "The company changed its form while you were reading. Nothing was sent.");
    const problems = this.problems(kept, edits);
    if (problems.length > 0)
      throw refuse(422, "fix_answers", "Some answers need another look. Nothing was sent.", { problems });
    if (company === "Oakline" && !kept.sentForm) {
      kept.sentForm = this.form(kept);
      throw refuse(503, "unknown_outcome", "We could not tell whether it was sent. Do not send it again yet.");
    }
    kept.sentForm = this.form(kept).map((one) => {
      const edit = edits.find((made) => made.fieldId === one.fieldId);
      const value = edit ? edit.value : one.value;
      return {
        ...one,
        value,
        shown:
          one.options
            ?.filter((option) => [value].flat().includes(option.value))
            .map((option) => option.label)
            .join(", ") || (edit ? null : one.shown),
      };
    });
    this.change(kept, { status: "sending", questionCount: 0, reviewExpiresAt: null });
    kept.next = { at: Date.now() + 8 * SECOND, to: (one) => this.sent(one) };
    return kept.app;
  }
  async reject(applicationId: string) {
    const kept = this.waiting(applicationId);
    this.change(kept, failed("review_rejected", "You decided not to send this one.", false, iso(Date.now())));
    this.free += 1;
    return kept.app;
  }

  async inbox({ cursor, limit = 25 }: PageInput) {
    const start = Number(cursor ?? 0);
    const messages = this.messages.slice(start, start + limit).map(({ to: _, text: __, ...message }) => message);
    return { messages, nextCursor: start + limit < this.messages.length ? String(start + limit) : null };
  }
  async message(messageId: string) {
    const message = this.messages.find((one) => one.messageId === messageId);
    if (!message) throw refuse(404, "message_not_found", "This message is gone.");
    return message;
  }

  async startPurchase({ applications }: PurchaseInput) {
    if (!this.canBuy) throw refuse(503, "packs_not_on_sale", "Packs are not on sale yet.");
    const purchase = pack(applications, Date.now());
    this.bought.unshift(purchase);
    return { ...purchase, checkoutUrl: `/packs/done?purchase=${purchase.purchaseId}` };
  }
  async purchase(purchaseId: string) {
    this.settle();
    const purchase = this.bought.find((one) => one.purchaseId === purchaseId);
    if (!purchase) throw refuse(404, "purchase_not_found", "This purchase belongs to another account.");
    return purchase;
  }
  async purchases() {
    this.settle();
    return this.bought;
  }
}

function pack(applications: number, at: number): Purchase {
  return {
    purchaseId: `pur_${crypto.randomUUID().slice(0, 8)}`,
    status: "pending",
    applications,
    takenBack: 0,
    amountCents: applications * PRICE_CENTS,
    createdAt: iso(at),
    paidAt: null,
  };
}

function failed(reason: string, message: string, canRetry: boolean, updatedAt: string): Partial<Application> {
  return {
    status: "failed",
    failure: { reason, message, canRetry },
    charged: false,
    questionCount: 0,
    reviewExpiresAt: null,
    updatedAt,
  };
}

function inWords(value: ReviewField["value"]): string {
  if (typeof value === "boolean") return value ? "Yes" : "No";
  return Array.isArray(value) ? value.join(", ") : String(value ?? "");
}
