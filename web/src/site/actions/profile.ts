"use server";

import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { MAX_RESUME_BYTES, profilePatchInput, searchSchema } from "@/contract/schema";
import { actAsPerson } from "../act";
import { toSave, type Wanted } from "../job-search";

export async function saveProfile(input: z.input<typeof profilePatchInput>) {
  return actAsPerson(profilePatchInput, input, (me, patch) => me.updateProfile(patch));
}

const wantedInput = searchSchema.omit({ titles: true, places: true, remote: true }).extend({
  title: searchSchema.shape.titles,
  place: searchSchema.shape.places,
  sort: z.enum(["relevance", "newest"]),
});

export async function saveSearch(input: Wanted) {
  return actAsPerson(wantedInput, input, async (me, wanted) => {
    await me.updateProfile({ search: toSave(wanted) });
  });
}

export async function uploadResume(form: FormData) {
  const file = z.instanceof(File);
  return actAsPerson(file, form.get("resume"), async (me, resume) => {
    if (resume.size > MAX_RESUME_BYTES) {
      throw new ApiError(413, "resume_too_large", "This file is over 4 MB. Save a smaller PDF and try again.");
    }
    const uploaded = await me.putResume({ bytes: new Uint8Array(await resume.arrayBuffer()), fileName: resume.name });
    // The titles they had are a first guess at what they look for, until they say so themselves.
    const { titles = [] } = uploaded.suggestions;
    if (titles.length > 0 && (await me.profile()).search.titles.length === 0) {
      await me.updateProfile({ search: { titles: titles.slice(0, 3) } });
    }
    return uploaded.resume;
  });
}

export async function deleteResume() {
  return actAsPerson(z.undefined(), undefined, (me) => me.deleteResume());
}
