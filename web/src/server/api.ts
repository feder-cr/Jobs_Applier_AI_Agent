// The contract's two interfaces, put together from one file for each area. The HTTP API, the pages and the MCP tools
// all come through here.
import type { PersonApi, PublicApi } from "../contract/api";
import { readAccount } from "./account";
import { aiApi } from "./ai";
import { answer } from "./applications/answer";
import { listApplications, readApplication } from "./applications/read";
import { approve, readReview, reject, saveDraft } from "./applications/review";
import { apply } from "./applications/start";
import { deleteData } from "./delete-data";
import { readInbox, readMessage } from "./inbox";
import { readJob, searchJobs } from "./jobs";
import { findKey, listKeys, type Person, revokeKey } from "./keys";
import { countAgainst } from "./limits";
import { logFailure } from "./log";
import { readOffer } from "./offer";
import { readProfile, updateProfile } from "./profile";
import { listPurchases, readPurchase, startPurchase } from "./purchases";
import { resumeApi } from "./resume";
import { deleteResume, getResume, putResume } from "./resume-file";
import { startSignIn, verifySignIn } from "./sign-in";
import { unanswered } from "./tsenta/outcome";

export const publicApi: PublicApi = {
  offer: async () => readOffer(),
  startSignIn,
  verifySignIn,
  async signedIn(apiKey) {
    const person = await findKey(apiKey, "person");
    if (!person) return null;
    await countAgainst("person", person.id);
    return personApi(person);
  },
};

export function personApi(person: Person): PersonApi {
  return inWords({
    email: person.email,
    keyId: person.keyId,
    account: () => readAccount(person),
    keys: () => listKeys(person),
    revokeKey: (keyId) => revokeKey(person, keyId),
    deleteData: () => deleteData(person),
    profile: () => readProfile(person),
    updateProfile: (patch) => updateProfile(person, patch),
    putResume: (file) => putResume(person, file),
    getResume: () => getResume(person),
    deleteResume: () => deleteResume(person),
    searchJobs: (search) => searchJobs(person, search),
    job: (listingId) => readJob(person, listingId),
    apply: (input) => apply(person, input),
    applications: (list) => listApplications(person, list),
    application: (applicationId) => readApplication(person, applicationId),
    answer: (applicationId, input) => answer(person, applicationId, input),
    review: (applicationId) => readReview(person, applicationId),
    saveReviewDraft: (applicationId, input) => saveDraft(person, applicationId, input),
    approve: (applicationId, input) => approve(person, applicationId, input),
    reject: (applicationId, reviewId) => reject(person, applicationId, reviewId),
    inbox: (page) => readInbox(person, page),
    message: (messageId) => readMessage(person, messageId),
    startPurchase: (input) => startPurchase(person, input),
    purchase: (purchaseId) => readPurchase(person, purchaseId),
    purchases: () => listPurchases(person),
    resumes: inWords(resumeApi(person)),
    ai: inWords(aiApi(person)),
  });
}

/** When the service behind us is out of reach, whoever asked hears it in words, whichever call it was. */
function inWords<Api extends object>(api: Api): Api {
  const methods = Object.entries(api).map(([name, method]) => {
    if (typeof method !== "function") return [name, method];
    const spoken = async (...input: unknown[]) => {
      try {
        return await method(...input);
      } catch (error) {
        const words = unanswered(error);
        if (words) logFailure("service_did_not_answer", error, { call: name });
        throw words ?? error;
      }
    };
    return [name, spoken];
  });
  return Object.fromEntries(methods);
}
