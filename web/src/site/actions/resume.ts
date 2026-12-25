"use server";

import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { type ResumeDraftInput, resumeDocumentSchema, resumeDraftInput } from "@/contract/schema";
import { actAsPerson } from "../act";

const listingId = z.string().min(1).max(128);

export async function saveResume(input: ResumeDraftInput) {
  return actAsPerson(resumeDraftInput, input, async (me, draft) => {
    return (await me.resumes.saveDraft(draft)).updatedAt as string;
  });
}

/** The person's yes: what is on their screen, saved as `updatedAt`, goes with their applications from now on. */
export async function sendWithApplications(input: { updatedAt: string }) {
  return actAsPerson(z.object({ updatedAt: z.iso.datetime() }), input, async (me, screen) => {
    if ((await me.resumes.draft()).updatedAt !== screen.updatedAt)
      throw new ApiError(
        409,
        "draft_changed",
        "Your resume was changed in another tab or app. Look at it again first.",
      );
    return (await me.resumes.useDraft()).resume;
  });
}

export async function readResumeAgain() {
  return actAsPerson(z.undefined(), undefined, (me) => me.resumes.readUpload());
}

/** The PDF they just uploaded takes the place of what they had begun to write. */
export async function startFromUpload(replaces: ResumeDraftInput["replaces"]) {
  return actAsPerson(resumeDraftInput.shape.replaces, replaces, async (me, seen) => {
    await me.resumes.saveDraft({ ...(await me.resumes.readUpload()), replaces: seen });
  });
}

/** The person's yes to a resume for one job, as they read it and with their own changes. */
export async function approveResumeFor(input: { listingId: string; document: ResumeDraftInput["document"] }) {
  return actAsPerson(z.object({ listingId, document: resumeDocumentSchema }), input, async (me, read) => {
    await me.resumes.approveTailored(read.listingId, read.document);
  });
}

export async function deleteResumeFor(input: { listingId: string }) {
  return actAsPerson(z.object({ listingId }), input, (me, read) => me.resumes.deleteTailored(read.listingId));
}
