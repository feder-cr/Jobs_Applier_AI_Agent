"use server";

import { z } from "zod";
import { answersInput, applyInput, reviewDraftInput, reviewRejectInput } from "@/contract/schema";
import { actAsPerson } from "../act";

const applicationId = z.string().min(1).max(200);

/** The person's yes to a list of jobs. The same `requestId` can be sent again: no job is applied to twice. */
export async function applyToJobs(input: z.input<typeof applyInput>) {
  return actAsPerson(applyInput, input, (me, read) => me.apply(read));
}

export async function answerQuestions(input: { applicationId: string } & z.input<typeof answersInput>) {
  return actAsPerson(answersInput.extend({ applicationId }), input, (me, { applicationId: id, answers }) =>
    me.answer(id, { answers }),
  );
}

export async function readReview(input: { applicationId: string }) {
  return actAsPerson(z.object({ applicationId }), input, (me, { applicationId: id }) => me.review(id));
}

export async function readApplication(input: { applicationId: string }) {
  return actAsPerson(z.object({ applicationId }), input, (me, { applicationId: id }) => me.application(id));
}

const reviewInput = reviewDraftInput.extend({ applicationId });

export async function saveReviewDraft(input: z.input<typeof reviewInput>) {
  return actAsPerson(reviewInput, input, (me, { applicationId: id, ...draft }) => me.saveReviewDraft(id, draft));
}

/** Sends the application: only the button under the form the person read calls this. */
export async function approveReview(input: z.input<typeof reviewInput>) {
  return actAsPerson(reviewInput, input, (me, { applicationId: id, ...draft }) => me.approve(id, draft));
}

export async function rejectReview(input: { applicationId: string; reviewId: string }) {
  return actAsPerson(reviewRejectInput.extend({ applicationId }), input, (me, { applicationId: id, reviewId }) =>
    me.reject(id, reviewId),
  );
}
