import { randomUUID } from "node:crypto";
import type { ResumeDocument, Search } from "../../contract/schema";
import { resumeText } from "../ai/resume-text";
import { personApi } from "../api";
import type { Person } from "../keys";

/**
 * What an agent may do in a person's name. The tools are given this and not the PersonApi, so that none of them can
 * send an application, approve or answer one, or buy anything, whatever is added to them later.
 */
export function agentFor(person: Person) {
  const me = personApi(person);
  return {
    profile: me.profile,
    updateSearch: async (search: Partial<Search>) => (await me.updateProfile({ search })).search,
    resume: async () => ({ ...(await resumeText(person)), document: (await me.resumes.draft()).document }),
    proposeResume: (listingId: string, document: ResumeDocument) => me.resumes.propose(listingId, document),
    searchJobs: me.searchJobs,
    job: me.job,
    saveScores: me.ai.saveScores,
    /** Always with a review: the person reads each filled form and sends it themselves. */
    prepare: (listingIds: string[]) =>
      me.apply({ requestId: randomUUID(), review: true, jobs: listingIds.map((listingId) => ({ listingId })) }),
    applications: me.applications,
    application: me.application,
    review: me.review,
    saveAnswerDrafts: me.ai.saveAnswerDrafts,
    messages: me.inbox,
    message: me.message,
  };
}

export type Agent = ReturnType<typeof agentFor>;
