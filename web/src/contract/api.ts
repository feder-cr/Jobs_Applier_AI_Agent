// The one seam in this app. The HTTP API, the pages and the MCP tools all go through these two interfaces, so a rule
// lives in one place and the three can never disagree. `src/server/api.ts` implements them; every refusal is an ApiError.
import type {
  Account,
  AiKeyInput,
  AiKeyProvider,
  AiStatus,
  AiTask,
  AiTaskInput,
  AnswersInput,
  Application,
  ApplicationDetail,
  ApplicationList,
  ApplicationPage,
  ApplyInput,
  ApplyResult,
  Deleted,
  DeviceKey,
  JobDetail,
  JobPage,
  JobSearch,
  MessageDetail,
  MessagePage,
  Offer,
  PageInput,
  Profile,
  ProfilePatch,
  Purchase,
  PurchaseInput,
  ResumeDocument,
  ResumeDraft,
  ResumeDraftInput,
  ResumeUploaded,
  Review,
  ReviewDraftInput,
  Score,
  SignedIn,
  SignInStarted,
  SignInVerifyInput,
  StartedPurchase,
  TailoredResume,
} from "./schema";

/** Who is asking, for throttles that count a visitor and not a person. */
export interface Visitor {
  ip: string;
}

/** What anyone can do. */
export interface PublicApi {
  offer(): Promise<Offer>;
  startSignIn(email: string, visitor: Visitor): Promise<SignInStarted>;
  verifySignIn(input: SignInVerifyInput, visitor: Visitor): Promise<SignedIn>;
  /** The person behind an AIHawk key, or null when it is unknown or revoked. Counts one request against their limit. */
  signedIn(apiKey: string): Promise<PersonApi | null>;
}

/** What a signed-in person can do. Every call is already theirs: no method takes a person's id. */
export interface PersonApi {
  readonly email: string;
  readonly keyId: string;
  account(): Promise<Account>;
  keys(): Promise<DeviceKey[]>;
  /** `current` signs this device out. */
  revokeKey(keyId: string): Promise<void>;
  deleteData(): Promise<Deleted>;
  profile(): Promise<Profile>;
  updateProfile(patch: ProfilePatch): Promise<Profile>;
  putResume(file: { bytes: Uint8Array; fileName: string }): Promise<ResumeUploaded>;
  getResume(): Promise<{ bytes: Uint8Array; fileName: string }>;
  deleteResume(): Promise<void>;
  searchJobs(search: JobSearch): Promise<JobPage>;
  job(listingId: string): Promise<JobDetail>;
  apply(input: ApplyInput): Promise<ApplyResult>;
  applications(list: ApplicationList): Promise<ApplicationPage>;
  application(applicationId: string): Promise<ApplicationDetail>;
  answer(applicationId: string, input: AnswersInput): Promise<Application>;
  /** The filled-in form, always read fresh. */
  review(applicationId: string): Promise<Review>;
  saveReviewDraft(applicationId: string, input: ReviewDraftInput): Promise<void>;
  /** Sends the application. Only ever called because the person pressed the button on the form they read. */
  approve(applicationId: string, input: ReviewDraftInput): Promise<Application>;
  reject(applicationId: string, reviewId: string): Promise<Application>;
  inbox(page: PageInput): Promise<MessagePage>;
  message(messageId: string): Promise<MessageDetail>;
  startPurchase(input: PurchaseInput): Promise<StartedPurchase>;
  purchase(purchaseId: string): Promise<Purchase>;
  purchases(): Promise<Purchase[]>;
  readonly resumes: ResumeApi;
  readonly ai: AiApi;
}

/** The resume builder. The uploaded PDF stays the default; nothing here replaces it until the person says so. */
export interface ResumeApi {
  /** The saved draft, or one read from the uploaded PDF by rules, or an empty one with their details. */
  draft(): Promise<ResumeDraft>;
  /** Reads the uploaded PDF again and returns the result without saving it. */
  readUpload(): Promise<ResumeDraft>;
  saveDraft(input: ResumeDraftInput): Promise<ResumeDraft>;
  render(input: ResumeDraftInput): Promise<Uint8Array>;
  /** Makes the saved draft the resume that goes with applications. */
  useDraft(): Promise<ResumeUploaded>;
  tailored(): Promise<TailoredResume[]>;
  /** Keeps a version for one job as a proposal. Refuses invented facts: ApiError 422 `not_in_resume`. */
  propose(listingId: string, document: ResumeDocument): Promise<TailoredResume>;
  approveTailored(listingId: string, document: ResumeDocument): Promise<TailoredResume>;
  deleteTailored(listingId: string): Promise<void>;
  renderTailored(listingId: string): Promise<Uint8Array>;
}

/** The person's own AI: what is connected, and the work it does for them. */
export interface AiApi {
  status(): Promise<AiStatus>;
  setKey(input: AiKeyInput): Promise<AiStatus>;
  deleteKey(provider: AiKeyProvider): Promise<AiStatus>;
  forgetComputer(computerId: string): Promise<AiStatus>;
  start(input: AiTaskInput): Promise<AiTask>;
  task(taskId: string): Promise<AiTask>;
  /** What an AI outside AIHawk worked out, saved through the MCP server. Same checks as our own tasks. */
  saveScores(scores: { listingId: string; score: Score }[]): Promise<{ saved: number }>;
  saveAnswerDrafts(
    applicationId: string,
    drafts: { fieldId: string; value: string | string[]; basis: string }[],
  ): Promise<{ saved: number }>;
}
