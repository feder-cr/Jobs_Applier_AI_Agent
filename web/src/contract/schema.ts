// What every AIHawk client (website, terminal, MCP) sends and receives.
// The HTTP API answers exactly these shapes; clients ignore fields they do not know.
import { z } from "zod";

export const PACK_SIZES = [100, 250, 1000] as const;
export const MAX_JOBS_PER_APPLY = 25;
export const MAX_RESUME_BYTES = 4 * 1024 * 1024;

const iso = z.string();

export const packSchema = z.object({ applications: z.number().int(), amountCents: z.number().int() });

export const offerSchema = z.object({
  freeApplications: z.number().int(),
  priceCents: z.number().int(),
  currency: z.literal("usd"),
  packs: z.array(packSchema),
  /** False while this site has no checkout. */
  packsOnSale: z.boolean(),
  termsVersion: z.string(),
  termsUrl: z.string(),
  privacyUrl: z.string(),
});

export const signInStartInput = z.object({ email: z.string().trim().min(3).max(254) });
export const signInStartedSchema = z.object({
  signInId: z.string(),
  sentTo: z.string(),
  expiresInSeconds: z.number().int(),
});
export const signInVerifyInput = z.object({
  signInId: z.uuid(),
  code: z.string().trim().min(4).max(12),
  acceptTerms: z.literal(true),
  device: z.string().trim().min(1).max(60),
});
export const signedInSchema = z.object({
  apiKey: z.string(),
  keyId: z.string(),
  email: z.string(),
  created: z.boolean(),
});

export const missingPart = z.enum(["resume", "details"]);
export const readySchema = z.object({
  resume: z.boolean(),
  details: z.boolean(),
  missing: z.array(missingPart),
});

export const accountSchema = z.object({
  email: z.string(),
  applicationsLeft: z.object({ free: z.number().int(), paid: z.number().int(), total: z.number().int() }),
  hasBought: z.boolean(),
  priceCents: z.number().int(),
  packs: z.array(packSchema),
  packsOnSale: z.boolean(),
  ready: readySchema,
});

export const keySchema = z.object({
  keyId: z.string(),
  device: z.string(),
  createdAt: iso,
  lastUsedAt: iso.nullable(),
  current: z.boolean(),
});

export const workAuthorizationSchema = z.object({
  country: z.string().length(2),
  authorized: z.boolean(),
  needsSponsorship: z.boolean(),
});

export const detailsSchema = z.object({
  firstName: z.string(),
  lastName: z.string(),
  email: z.string(),
  phone: z.string(),
  country: z.string(),
  postalCode: z.string(),
  city: z.string().nullable(),
  state: z.string().nullable(),
  linkedin: z.string().nullable(),
  github: z.string().nullable(),
  website: z.string().nullable(),
  workAuthorizations: z.array(workAuthorizationSchema),
});

export const WORKPLACES = ["remote", "hybrid", "onsite"] as const;
export const LEVELS = ["internship", "entry", "mid", "senior"] as const;
export const EMPLOYMENTS = ["full_time", "part_time", "contract"] as const;
export const FIELDS = [
  "software",
  "data",
  "product",
  "design",
  "it",
  "engineering",
  "research",
  "marketing",
  "sales",
  "operations",
  "people",
  "finance",
  "consulting",
  "legal",
  "healthcare",
  "education",
] as const;
export const CURRENCIES = ["USD", "EUR", "GBP", "CAD", "AUD", "CHF", "INR", "SGD"] as const;

/** What narrows a search beside the titles and the places. An empty list, 0 and false ask for nothing. */
const filters = {
  /** With "remote" and a place, remote jobs count from anywhere in the country of that place. */
  workplace: z.array(z.enum(WORKPLACES)).max(WORKPLACES.length),
  level: z.array(z.enum(LEVELS)).max(LEVELS.length),
  employment: z.array(z.enum(EMPLOYMENTS)).max(EMPLOYMENTS.length),
  field: z.array(z.enum(FIELDS)).max(FIELDS.length),
  /** A year, in `payCurrency`. Only jobs that say what they pay are found then. */
  payFrom: z.number().int().min(0).max(100_000_000),
  payCurrency: z.enum(CURRENCIES),
  company: z.array(z.string().trim().min(2).max(80)).max(5),
  excludeCompany: z.array(z.string().trim().min(2).max(80)).max(20),
  /** Employers that sponsored a visa in the United States before, without the jobs that say they do not. */
  visa: z.boolean(),
  /** Without the jobs that ask for a security clearance or for US citizenship. */
  noClearance: z.boolean(),
};

export const searchSchema = z.object({
  titles: z.array(z.string()),
  places: z.array(z.string()),
  /** Remote jobs too, beside those in the places. */
  remote: z.boolean(),
  exclude: z.array(z.string()),
  postedWithinDays: z.number().int(),
  ...filters,
});

export const resumeSchema = z.object({ fileName: z.string(), bytes: z.number().int(), uploadedAt: iso });

/** Where companies write to: an address of AIHawk's, made with their first application. Null until then. */
export const mailSchema = z.object({ address: z.string().nullable() });

export const profileSchema = z.object({
  details: detailsSchema,
  resume: resumeSchema.nullable(),
  search: searchSchema,
  mail: mailSchema,
  ready: readySchema,
});

export const profilePatchInput = z.object({
  details: detailsSchema.partial().optional(),
  search: searchSchema.partial().optional(),
});

export const resumeUploadedSchema = z.object({
  resume: resumeSchema,
  suggestions: z.object({
    firstName: z.string().optional(),
    lastName: z.string().optional(),
    email: z.string().optional(),
    phone: z.string().optional(),
    linkedin: z.string().optional(),
    github: z.string().optional(),
    website: z.string().optional(),
    titles: z.array(z.string()).optional(),
  }),
});

export const applicationStatus = z.enum([
  "sending",
  "needs_review",
  "needs_answers",
  "sent",
  "not_confirmed",
  "failed",
]);

/** How well a job fits the person's resume, from 1 to 5, as their own AI judged it. */
export const scoreSchema = z.object({ value: z.number().int().min(1).max(5), reason: z.string().max(400) });

export const jobSchema = z.object({
  listingId: z.string(),
  title: z.string(),
  company: z.string(),
  /** Where the logo of the company is on this site, for its own pages. Null when nobody knows. */
  logo: z.string().nullable(),
  locations: z.array(z.string()),
  workplace: z.enum(["remote", "hybrid", "onsite"]).nullable(),
  employment: z.string().nullable(),
  salary: z.string().nullable(),
  postedAt: iso.nullable(),
  url: z.string(),
  application: z.object({ applicationId: z.string(), status: applicationStatus }).nullable(),
  score: scoreSchema.nullable(),
});
export const jobDetailSchema = jobSchema.extend({
  description: z.string().nullable(),
  /** A resume made for this job, when there is one. An approved one goes with the application. */
  tailoredResume: z.enum(["proposed", "approved"]).nullable(),
});

export const jobSearchInput = z.object({
  title: z.array(z.string().trim().min(2).max(120)).max(8).optional(),
  place: z.array(z.string().trim().min(2).max(120)).max(8).optional(),
  exclude: z.array(z.string().trim().min(1).max(60)).max(20).optional(),
  remote: z.boolean().optional(),
  postedWithinDays: z.number().int().min(1).max(30).optional(),
  ...z.object(filters).partial().shape,
  sort: z.enum(["relevance", "newest"]).optional(),
  limit: z.number().int().min(1).max(100).optional(),
  cursor: z.string().max(4000).optional(),
});
export const jobPageSchema = z.object({
  jobs: z.array(jobSchema),
  nextCursor: z.string().nullable(),
  unknownPlaces: z.array(z.string()),
});

export const applicationSchema = z.object({
  applicationId: z.string(),
  status: applicationStatus,
  listingId: z.string().nullable(),
  title: z.string().nullable(),
  company: z.string().nullable(),
  url: z.string().nullable(),
  createdAt: iso,
  updatedAt: iso,
  sentAt: iso.nullable(),
  confirmed: z.boolean().nullable(),
  failure: z.object({ reason: z.string(), message: z.string(), canRetry: z.boolean() }).nullable(),
  /** Whether it used one of the person's applications. Null until that is known. */
  charged: z.boolean().nullable(),
  /** Questions still open, in the review or outside it. */
  questionCount: z.number().int(),
  /** Whether the person reads the filled form before it is sent. */
  review: z.boolean(),
  reviewExpiresAt: iso.nullable(),
});

export const questionSchema = z.object({
  questionId: z.string(),
  label: z.string(),
  kind: z.enum(["text", "choice", "choices", "yes_no", "date"]),
  choices: z.array(z.object({ label: z.string(), value: z.string() })).nullable(),
  context: z.string().nullable(),
});

export const fieldValue = z.union([z.string(), z.number(), z.boolean(), z.array(z.string())]);

/** One line of the employer's form as it stands filled in. The words are the employer's: show them as text. */
export const reviewFieldSchema = z.object({
  fieldId: z.string(),
  section: z.string().nullable(),
  label: z.string(),
  /** text, textarea, single_select, radio, multi_select, checkbox, boolean, date, phone, email, url, file,
   *  cover_letter, typeahead, display. Treat any other like text. */
  kind: z.string(),
  value: fieldValue.nullable(),
  /** The value in words, when the value is a code. */
  shown: z.string().nullable(),
  options: z.array(z.object({ label: z.string(), value: z.string() })).nullable(),
  required: z.boolean(),
  editable: z.boolean(),
  needsAnswer: z.boolean(),
  fileName: z.string().nullable(),
  /** An upload that may be left out of the application. */
  removable: z.boolean(),
  links: z.array(z.object({ label: z.string(), url: z.string() })),
  /** An answer proposed by the person's own AI. Never sent unless they keep it. */
  draft: z.object({ value: fieldValue, basis: z.string() }).nullable(),
});

export const editSchema = z.object({
  fieldId: z.string().min(1).max(640),
  value: z.union([z.string().max(10_000), z.number(), z.boolean(), z.array(z.string().max(1000)).max(200)]).nullable(),
});

export const reviewSchema = z.object({
  application: applicationSchema,
  /** Names exactly this version of the form. An approval must carry the one the person read. */
  reviewId: z.string(),
  fields: z.array(reviewFieldSchema),
  /** What goes along without a line of its own in the form. */
  sentWithIt: z.object({
    name: z.string(),
    email: z.string(),
    phone: z.string(),
    place: z.string(),
    resumeFileName: z.string(),
    tailored: z.boolean(),
  }),
  /** Edits the person made earlier and has not sent. */
  edits: z.array(editSchema),
  expiresAt: iso,
});

export const reviewDraftInput = z.object({ reviewId: z.string().min(1).max(128), edits: z.array(editSchema).max(200) });
export const reviewRejectInput = z.object({ reviewId: z.string().min(1).max(128) });

export const applicationDetailSchema = applicationSchema.extend({
  questions: z.array(questionSchema),
  answers: z.array(z.object({ label: z.string(), value: z.string() })),
});

export const applicationPageSchema = z.object({
  applications: z.array(applicationSchema),
  nextCursor: z.string().nullable(),
  counts: z.object({
    waiting: z.number().int(),
    sending: z.number().int(),
    sent: z.number().int(),
    failed: z.number().int(),
  }),
});
export const applicationListInput = z.object({
  status: applicationStatus.optional(),
  limit: z.number().int().min(1).max(100).optional(),
  cursor: z.string().max(400).optional(),
});

export const applyInput = z.object({
  requestId: z.uuid(),
  /** True, the default: fill in the form, then wait for the person to read and approve it. */
  review: z.boolean().optional(),
  jobs: z
    .array(z.union([z.object({ listingId: z.string().min(1).max(128) }), z.object({ jobUrl: z.url().max(2048) })]))
    .min(1)
    .max(MAX_JOBS_PER_APPLY),
});
export const applyRefusal = z.enum([
  "no_applications_left",
  "already_applied",
  "job_closed",
  "not_supported",
  "not_reviewable",
  "on_hold",
  "try_later",
  "refused",
]);
export const applyResultSchema = z.object({
  results: z.array(
    z.discriminatedUnion("ok", [
      z.object({
        ok: z.literal(true),
        listingId: z.string().nullable(),
        jobUrl: z.string().nullable(),
        application: applicationSchema,
      }),
      z.object({
        ok: z.literal(false),
        listingId: z.string().nullable(),
        jobUrl: z.string().nullable(),
        code: applyRefusal,
        message: z.string(),
        application: applicationSchema.optional(),
      }),
    ]),
  ),
  applicationsLeft: accountSchema.shape.applicationsLeft,
});

export const answersInput = z.object({
  answers: z
    .array(
      z.object({
        questionId: z.string().min(1).max(400),
        value: z.union([z.string().max(3000), z.array(z.string().max(3000)).max(100)]),
      }),
    )
    .min(1)
    .max(200),
});

export const messageSchema = z.object({
  messageId: z.string(),
  from: z.string(),
  fromName: z.string().nullable(),
  subject: z.string().nullable(),
  preview: z.string().nullable(),
  receivedAt: iso,
  isCode: z.boolean(),
});
export const messageDetailSchema = messageSchema.extend({ to: z.string(), text: z.string() });
export const messagePageSchema = z.object({ messages: z.array(messageSchema), nextCursor: z.string().nullable() });
export const pageInput = z.object({
  limit: z.number().int().min(1).max(100).optional(),
  cursor: z.string().max(400).optional(),
});

/** `done` is false while something of theirs is still being sent. The rest is deleted right after, by itself. */
export const deletedSchema = z.object({ done: z.boolean() });

export const purchaseInput = z.object({
  applications: z.union([z.literal(100), z.literal(250), z.literal(1000)]),
});
export const purchaseSchema = z.object({
  purchaseId: z.string(),
  status: z.enum(["pending", "paid", "refunded"]),
  applications: z.number().int(),
  /** How many of them a refund took off the account. It takes none that were used already. */
  takenBack: z.number().int(),
  amountCents: z.number().int(),
  createdAt: iso,
  paidAt: iso.nullable(),
});
export const startedPurchaseSchema = purchaseSchema.extend({ checkoutUrl: z.string() });

// ---------------------------------------------------------------- resume builder

const line = z.string().max(400);
const month = z.string().regex(/^\d{4}(-\d{2})?$/);

/** A part of JSON Resume (jsonresume.org), so it can be taken elsewhere. */
export const resumeDocumentSchema = z.object({
  basics: z.object({
    name: line,
    label: line.nullable(),
    email: line.nullable(),
    phone: line.nullable(),
    url: line.nullable(),
    summary: z.string().max(2000).nullable(),
    location: z.object({ city: line.nullable(), region: line.nullable(), countryCode: z.string().max(2).nullable() }),
    profiles: z.array(z.object({ network: line, url: line })).max(6),
  }),
  work: z
    .array(
      z.object({
        name: line,
        position: line,
        location: line.nullable(),
        startDate: month.nullable(),
        endDate: month.nullable(),
        highlights: z.array(z.string().max(1000)).max(20),
      }),
    )
    .max(30),
  education: z
    .array(
      z.object({
        institution: line,
        studyType: line.nullable(),
        area: line.nullable(),
        startDate: month.nullable(),
        endDate: month.nullable(),
        score: line.nullable(),
      }),
    )
    .max(15),
  skills: z.array(z.object({ name: line, keywords: z.array(line).max(60) })).max(20),
  projects: z
    .array(
      z.object({
        name: line,
        url: line.nullable(),
        date: month.nullable(),
        description: z.string().max(1000).nullable(),
      }),
    )
    .max(20),
  certificates: z.array(z.object({ name: line, issuer: line.nullable(), date: month.nullable() })).max(20),
  languages: z.array(z.object({ language: line, fluency: line.nullable() })).max(20),
});

export const templateName = z.enum(["classic", "modern", "compact", "timeline"]);
export const resumeLook = z.object({
  template: templateName,
  paper: z.enum(["letter", "a4"]),
  language: z.enum(["en", "de"]),
});
export const resumeDraftSchema = z.object({
  document: resumeDocumentSchema,
  look: resumeLook,
  /** Paths of values a rule guessed from the PDF, for the person to check: "work.0.startDate". */
  unsure: z.array(z.string()),
  updatedAt: iso.nullable(),
});
export const resumeDraftInput = z.object({
  document: resumeDocumentSchema,
  look: resumeLook,
  /** The guesses the person has not checked yet. Without them, the whole draft counts as checked. */
  unsure: z.array(z.string().max(100)).max(500).optional(),
  /**
   * The `updatedAt` of the draft this was written from, or null when there was none. When another was saved since, this
   * one is refused with 409 `draft_changed`. Without it, whatever is saved is replaced.
   */
  replaces: z.iso.datetime().nullable().optional(),
});

export const resumeChange = z.object({
  /** Where in the document: "work.0.highlights.2", "basics.summary". */
  path: z.string(),
  before: z.string().nullable(),
  after: z.string().nullable(),
});
export const tailoredResumeSchema = z.object({
  listingId: z.string(),
  jobTitle: z.string().nullable(),
  company: z.string().nullable(),
  state: z.enum(["proposed", "approved"]),
  document: resumeDocumentSchema,
  look: resumeLook,
  changes: z.array(resumeChange),
  createdAt: iso,
});

// ---------------------------------------------------------------- the person's own AI

/** Where the thinking happens. chatgpt_plan runs on the person's computer; the others with a key they gave. */
export const aiProviderId = z.enum(["chatgpt_plan", "openrouter", "orcarouter", "anthropic", "openai"]);
export const aiKeyProvider = aiProviderId.exclude(["chatgpt_plan"]);

export const aiStatusSchema = z.object({
  /** What a task would use now, or null when nothing is connected. */
  active: aiProviderId.nullable(),
  keys: z.array(
    z.object({ provider: aiKeyProvider, lastFour: z.string(), addedAt: iso, problem: z.string().nullable() }),
  ),
  computers: z.array(
    z.object({
      computerId: z.string(),
      name: z.string(),
      online: z.boolean(),
      lastSeenAt: iso.nullable(),
      chatgpt: z.enum(["ready", "signed_out", "limit"]),
    }),
  ),
  /** Whether this site offers the ChatGPT plan through a linked computer. */
  chatgptPlanOffered: z.boolean(),
});
export const aiKeyInput = z.object({ provider: aiKeyProvider, key: z.string().trim().min(8).max(400) });

export const aiTaskKind = z.enum(["score_jobs", "tailor_resume", "draft_answers"]);
export const aiTaskInput = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("score_jobs"), listingIds: z.array(z.string().min(1).max(128)).min(1).max(10) }),
  z.object({ kind: z.literal("tailor_resume"), listingId: z.string().min(1).max(128) }),
  z.object({ kind: z.literal("draft_answers"), applicationId: z.string().min(1).max(128) }),
]);
export const aiTaskSchema = z.object({
  taskId: z.string(),
  kind: aiTaskKind,
  state: z.enum(["waiting", "working", "done", "failed"]),
  /** What went wrong, in words, when it failed. */
  message: z.string().nullable(),
});

export type Offer = z.infer<typeof offerSchema>;
export type Pack = z.infer<typeof packSchema>;
export type SignInStarted = z.infer<typeof signInStartedSchema>;
export type SignInVerifyInput = z.infer<typeof signInVerifyInput>;
export type SignedIn = z.infer<typeof signedInSchema>;
export type Account = z.infer<typeof accountSchema>;
export type DeviceKey = z.infer<typeof keySchema>;
export type Deleted = z.infer<typeof deletedSchema>;
export type Details = z.infer<typeof detailsSchema>;
export type Search = z.infer<typeof searchSchema>;
export type Profile = z.infer<typeof profileSchema>;
export type ProfilePatch = z.infer<typeof profilePatchInput>;
export type ResumeUploaded = z.infer<typeof resumeUploadedSchema>;
export type Job = z.infer<typeof jobSchema>;
export type JobDetail = z.infer<typeof jobDetailSchema>;
export type JobSearch = z.infer<typeof jobSearchInput>;
export type JobPage = z.infer<typeof jobPageSchema>;
export type ApplicationStatus = z.infer<typeof applicationStatus>;
export type Application = z.infer<typeof applicationSchema>;
export type ApplicationDetail = z.infer<typeof applicationDetailSchema>;
export type ApplicationPage = z.infer<typeof applicationPageSchema>;
export type ApplicationList = z.infer<typeof applicationListInput>;
export type Question = z.infer<typeof questionSchema>;
export type ApplyInput = z.infer<typeof applyInput>;
export type ApplyResult = z.infer<typeof applyResultSchema>;
export type AnswersInput = z.infer<typeof answersInput>;
export type Message = z.infer<typeof messageSchema>;
export type MessageDetail = z.infer<typeof messageDetailSchema>;
export type MessagePage = z.infer<typeof messagePageSchema>;
export type PageInput = z.infer<typeof pageInput>;
export type PurchaseInput = z.infer<typeof purchaseInput>;
export type Purchase = z.infer<typeof purchaseSchema>;
export type StartedPurchase = z.infer<typeof startedPurchaseSchema>;
export type Score = z.infer<typeof scoreSchema>;
export type ReviewField = z.infer<typeof reviewFieldSchema>;
export type Edit = z.infer<typeof editSchema>;
export type Review = z.infer<typeof reviewSchema>;
export type ReviewDraftInput = z.infer<typeof reviewDraftInput>;
export type ResumeDocument = z.infer<typeof resumeDocumentSchema>;
export type ResumeLook = z.infer<typeof resumeLook>;
export type ResumeDraft = z.infer<typeof resumeDraftSchema>;
export type ResumeDraftInput = z.infer<typeof resumeDraftInput>;
export type ResumeChange = z.infer<typeof resumeChange>;
export type TailoredResume = z.infer<typeof tailoredResumeSchema>;
export type AiProviderId = z.infer<typeof aiProviderId>;
export type AiKeyProvider = z.infer<typeof aiKeyProvider>;
export type AiStatus = z.infer<typeof aiStatusSchema>;
export type AiKeyInput = z.infer<typeof aiKeyInput>;
export type AiTaskInput = z.infer<typeof aiTaskInput>;
export type AiTask = z.infer<typeof aiTaskSchema>;
