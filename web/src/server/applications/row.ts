// An application as the database has it, and as the person sees it.
import type { Application, ApplicationDetail, ApplicationStatus } from "../../contract/schema";
import { open, seal } from "../crypto";
import { webLink } from "../text";
import type { ApplicationEvent } from "../tsenta/client";
import { failureWords, refusalOf } from "./words";

export interface Row {
  id: string;
  person_id: string;
  job_key: string;
  listing_id: string | null;
  job_url: string | null;
  title: string | null;
  company: string | null;
  review: boolean;
  state: "accepting" | "accepted" | "refused";
  refusal_code: string | null;
  sent_id: string | null;
  event: Buffer | null;
  review_id: string | null;
  review_expires_at: Date | null;
  question_count: number;
  submitted_at: Date | null;
  reads: number;
  created_at: Date;
  updated_at: Date;
  shown: ApplicationStatus;
}

/** An application that may have arrived stays in the way of another one, and that is how it is told from a failed one. */
export const SHOWN = `CASE
  WHEN state = 'refused' THEN 'failed'
  WHEN status = 'NEEDS_REVIEW' THEN 'needs_review'
  WHEN status = 'NEEDS_ANSWERS' THEN 'needs_answers'
  WHEN status = 'SUBMITTED' THEN 'sent'
  WHEN status = 'FAILED' THEN CASE WHEN blocks_job THEN 'not_confirmed' ELSE 'failed' END
  ELSE 'sending' END`;

/** Everything a list shows. The request and the answers are large, so only what needs them reads them. */
export const ROW = `applications.id, person_id, job_key, listing_id, job_url, title, company, review, state,
  refusal_code, sent_id, event, review_id, review_expires_at, question_count, submitted_at, reads,
  applications.created_at, applications.updated_at, ${SHOWN} AS shown`;

/** What is kept of the API's last word: no form, and no links that stop working in minutes. */
export type KeptEvent = Pick<
  ApplicationEvent,
  "status" | "questions" | "submission" | "failure" | "failureReason" | "refunded"
>;

/** One answer of a form that was approved or sent. */
export type Line = ApplicationDetail["answers"][number];

export function sealJson(purpose: "event" | "request" | "answers" | "review", owner: string, value: unknown): Buffer {
  return seal(purpose, owner, JSON.stringify(value));
}

export function openJson<T>(purpose: Parameters<typeof sealJson>[0], owner: string, sealed: Buffer): T {
  return JSON.parse(open(purpose, owner, sealed).toString()) as T;
}

export const eventOf = (row: Row) => row.event && openJson<KeptEvent>("event", row.person_id, row.event);

export function applicationOf(row: Row): Application {
  const event = eventOf(row);
  const waits = row.shown === "needs_review" || row.shown === "needs_answers";
  const proof = event?.submission?.proof;
  return {
    applicationId: row.id,
    status: row.shown,
    listingId: row.listing_id,
    title: row.title,
    company: row.company,
    url: row.job_url && webLink(row.job_url),
    createdAt: row.created_at.toISOString(),
    updatedAt: row.updated_at.toISOString(),
    sentAt: row.submitted_at?.toISOString() ?? null,
    confirmed: row.shown === "sent" ? proof !== undefined && proof !== "none" && proof !== "not_recorded" : null,
    failure: failureOf(row, event),
    charged: row.shown === "sent" ? true : row.state === "refused" || event?.refunded ? false : null,
    questionCount: waits ? row.question_count : 0,
    review: row.review,
    reviewExpiresAt: (row.shown === "needs_review" && row.review_expires_at?.toISOString()) || null,
  };
}

function failureOf(row: Row, event: KeptEvent | null): Application["failure"] {
  if (row.state === "refused") {
    const { code, message } = refusalOf(row.refusal_code);
    return { reason: row.refusal_code ?? code, message, canRetry: code !== "already_applied" && code !== "job_closed" };
  }
  if (event?.status !== "FAILED") return null;
  const { failure, failureReason } = event;
  return failureWords(failure ?? { reason: "submission_failed", retryable: false, ...known(failureReason) });
}

const known = (reason: string | null | undefined) => (reason ? { reason: reason as "submission_failed" } : {});
