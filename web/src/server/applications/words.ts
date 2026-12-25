// Every reason the API gives for not sending an application, in words for the person whose application it is.
import type { ApplyResult } from "../../contract/schema";
import { cleanLine } from "../text";
import type { Failure, FailureReason, JobUrlRefusal } from "../tsenta/client";

type RefusalCode = Extract<ApplyResult["results"][number], { ok: false }>["code"];

export interface Refusal {
  code: RefusalCode;
  message: string;
  /** It is about the person and not the job, so the other jobs of the batch would be refused too. */
  everyJob?: true;
}

const NOT_HERE: Refusal = {
  code: "not_supported",
  message: "AIHawk cannot apply to this job. Apply on the company's site.",
};
export const ALREADY_APPLIED: Refusal = { code: "already_applied", message: "You have applied to this job already." };
export const JOB_CLOSED: Refusal = {
  code: "job_closed",
  message: "This job is closed. The company takes no more applications.",
};
export const NONE_LEFT: Refusal = {
  code: "no_applications_left",
  message: "You have no applications left.",
  everyJob: true,
};
export const NO_ANSWER: Refusal = {
  code: "try_later",
  message: "There was no answer for this job, so nothing was sent. Try again in a minute.",
};
/** What a refusal of AIHawk's own account is kept as, whatever it said: the person can do nothing about any of them. */
export const OUR_TROUBLE = "aihawk_unavailable";

const LATER = "This company's site takes no applications right now. Try again later.";
const NO_MAIL: Refusal = {
  code: "try_later",
  message: "Your AIHawk inbox was not ready, so nothing was sent. Try again later.",
  everyJob: true,
};

const SITES: Record<JobUrlRefusal, Refusal> = {
  invalid_job_url: { code: "not_supported", message: "This address does not lead to a job. Check it and try again." },
  unsupported_ats: NOT_HERE,
  restricted_job: { code: "not_supported", message: "This job is not open to everyone, so AIHawk cannot apply to it." },
  blocked_employer: {
    code: "not_supported",
    message: "This job is from an agency or a job board. Find it on the company's own site.",
  },
  job_board_link: {
    code: "not_supported",
    message: "This address is a job board's. Open the job there, press Apply, and use the address that opens.",
  },
  unknown_sandbox_job: NOT_HERE,
  assessment_required: {
    code: "not_supported",
    message: "This company starts with a test that only you can take. Apply on its site.",
  },
  sign_in_required: {
    code: "not_supported",
    message: "This company only takes applications from people signed in on its site. Apply there.",
  },
  site_paused: { code: "try_later", message: LATER },
  unavailable: { code: "try_later", message: LATER },
};

const REFUSALS: Record<string, Refusal> = {
  ...SITES,
  unsupported_listing: NOT_HERE,
  unsupported_job: NOT_HERE,
  review_unsupported: {
    code: "not_reviewable",
    message: "This company's form cannot be shown before it is sent. You can send this application without reading it.",
  },
  already_applied: ALREADY_APPLIED,
  job_closed: JOB_CLOSED,
  application_deleted: { code: "refused", message: "This application is gone and was not sent. You can apply again." },
  application_held: {
    code: "on_hold",
    message: "Your applications to this company are on hold for now. Try again later.",
  },
  member_unavailable: {
    code: "try_later",
    message: "Your data is still being erased. Try again in a few minutes.",
    everyJob: true,
  },
  rate_limited: { code: "try_later", message: "Too much at once. Try again in a minute.", everyJob: true },
  [OUR_TROUBLE]: {
    code: "try_later",
    message: "AIHawk cannot do this right now. Try again later.",
    everyJob: true,
  },
  missing_fields: {
    code: "refused",
    message: "Something is missing in your details. Check your name, phone number and address.",
    everyJob: true,
  },
  invalid_candidate: {
    code: "refused",
    message: "Something in your details is not right. Check your phone number, address and links.",
    everyJob: true,
  },
  invalid_resume: {
    code: "refused",
    message: "Your resume could not be read. Save it as a PDF again and upload it.",
    everyJob: true,
  },
  mailbox_not_configured: NO_MAIL,
  inbox_not_created: NO_MAIL,
  inbox_address_mismatch: NO_MAIL,
};

export function refusalOf(code: string | null): Refusal {
  return REFUSALS[code ?? ""] ?? { code: "refused", message: "This application was not taken, and nothing was sent." };
}

/** `again`: a new application makes sense once the person did what the words say, whatever the API thinks of repeating. */
const FAILURES: Record<FailureReason, { message: string; again?: true }> = {
  job_closed: { message: "The company closed this job before the application was sent." },
  already_applied: { message: "The company says you applied to this job before, so nothing new was sent." },
  outcome_unconfirmed: {
    message: "It may have arrived. AIHawk will not send it again. Look for an email from the company.",
  },
  missing_candidate_fields: { message: "The company's form asks for something your details do not say.", again: true },
  answer_rejected: { message: "The company's site did not take one of the answers.", again: true },
  screened_out: { message: "The company's own questions ended this application." },
  employer_account_required: {
    message: "This company only takes applications from people with an account on its site. Apply there.",
  },
  employer_account_exists: { message: "You have an account on this company's site already. Sign in and apply there." },
  employer_verification_failed: { message: "The company's site could not confirm your email. Apply there yourself." },
  email_code_not_received: { message: "The company sends a code by email, and it did not arrive in time." },
  identity_verification_required: {
    message: "The company asks for proof of who you are, which only you can give. Apply on its site.",
  },
  assessment_required: { message: "The company asks for a test that only you can take. Apply on its site." },
  manual_step_required: { message: "The company's site has a step that only you can do. Finish there." },
  upload_required: { message: "The company asks for a document besides your resume. Apply on its site." },
  resume_upload_failed: { message: "The company's site did not take your resume file.", again: true },
  bot_protection: { message: "The company's site did not let the application through. Try again later." },
  site_unavailable: { message: "The company's site did not answer. Nothing was sent. Try again later." },
  application_limit_reached: { message: "You reached this site's limit of applications. Try again later." },
  unsupported_listing: { message: "AIHawk cannot apply on the site this job is on. Apply there yourself." },
  unsupported_screening_fields: {
    message: "The company's form asks for something only you may type, like an identity number. Apply on its site.",
  },
  review_rejected: { message: "You decided not to send this one.", again: true },
  review_expired: { message: "The form waited 7 days for you and was not sent." },
  answers_expired: { message: "The questions waited 7 days for you, and the application was not sent." },
  application_held: { message: "Your applications to this company are on hold for now. Try again later." },
  cancelled: { message: "This application was cancelled before it was sent." },
  job_board_account_changed: { message: "Something changed before this application could start. Try again." },
  mailbox_not_configured: { message: NO_MAIL.message, again: true },
  application_queue_unavailable: { message: "This application could not start in time. Try again." },
  sandbox_declined: { message: "The company's own questions ended this application." },
  submission_failed: { message: "The company's site did not take this application and did not say why." },
};

/** The words for a failed application. What the API says about it is written for us and not for the person. */
export function failureWords(failure: Pick<Failure, "reason" | "retryable" | "fields">): {
  reason: string;
  message: string;
  canRetry: boolean;
} {
  const known = FAILURES[failure.reason] as (typeof FAILURES)[FailureReason] | undefined;
  const asked = (failure.fields ?? []).slice(0, 5).map(cleanLine).join(", ");
  const { message } = known ?? FAILURES.submission_failed;
  return {
    reason: failure.reason,
    message: asked ? `${message} It is about: ${asked}.` : message,
    canRetry: known?.again ?? failure.retryable,
  };
}
