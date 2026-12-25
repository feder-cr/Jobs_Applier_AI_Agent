// The one place that talks to Tsenta, and the only file that imports its SDK. AIHawk has one account there, and each
// person is a member of it: the rest of the server sees the calls below, which are always about one person.
import {
  type Answer,
  type ApplicationAccepted,
  type ApplicationEvent,
  type CatalogJobDetail,
  type CatalogJobsPage,
  type CatalogJobsQuery,
  type CreateApplicationRequest,
  type CreateInboxRequest,
  type InboxMessage,
  type InboxMessageDetail,
  type ReviewApplicationRequest,
  type ReviewApplicationResult,
  Tsenta,
} from "@tsenta/sdk";
import { env } from "../env";
import { logFailure } from "../log";
import { isOurTrouble } from "./outcome";

export type * from "@tsenta/sdk";
export { APIConnectionError, APIError, unansweredFields } from "@tsenta/sdk";

/** What an application is sent with. The key and the id are stored before the call, so that a repeat is the same call. */
export type ApplicationBody = Omit<CreateApplicationRequest, "externalUserId" | "mailSource">;
interface ApplicationIds {
  idempotencyKey: string;
  requestId: string;
}

export interface Service {
  searchJobs(query: CatalogJobsQuery): Promise<CatalogJobsPage>;
  job(listingId: string): Promise<CatalogJobDetail>;
  apply(body: ApplicationBody, ids: ApplicationIds): Promise<ApplicationAccepted>;
  application(applicationId: string): Promise<ApplicationEvent>;
  answer(applicationId: string, answers: Answer[]): Promise<ApplicationAccepted>;
  review(applicationId: string, decision: ReviewApplicationRequest): Promise<ReviewApplicationResult>;
  /** The address companies write to. Made the first time, and the same one ever after. */
  createInbox(name: CreateInboxRequest): Promise<string>;
  message(messageId: string): Promise<InboxMessageDetail>;
  /** Erases what is kept of the person there. */
  deleteMember(): Promise<void>;
}

/** Mail of everyone, oldest first. `personId` is null when it is for nobody we know. */
export interface MailPage {
  messages: (InboxMessage & { personId: string | null })[];
  nextCursor: string | null;
  hasMore: boolean;
}

interface Connections {
  service(personId: string, within?: number): Service;
  mail(cursor: string | null): Promise<MailPage>;
}
let connections: Connections = { service: connect, mail: readMail };

/** For tests, which never reach the API: everything asked from now on is answered by these. */
export function replaceService(replacement: Connections): void {
  connections = replacement;
}

/**
 * How long to wait for what a page can be shown without, or what is read again in a minute anyway, in milliseconds.
 * Such a call has no second try, so that an API that hangs does not hold up everything else.
 */
export const BRIEFLY = 5000;

export const serviceFor = (personId: string, within?: number): Service => connections.service(personId, within);
export const everyonesMail = (cursor: string | null): Promise<MailPage> => connections.mail(cursor);

class PatientForASecond extends Tsenta {
  /** Someone is waiting: the second try comes soon, whatever wait was asked for, and a second refusal is passed on. */
  protected override sleep(milliseconds: number, signal: AbortSignal | undefined): Promise<void> {
    return super.sleep(Math.min(milliseconds, 1500), signal);
  }

  /** What is wrong with our account is wrong for everyone, so it is in the log whoever met it and whatever they hear. */
  protected override async send<T>(...call: Parameters<Tsenta["send"]>): Promise<T> {
    try {
      return await super.send<T>(...call);
    } catch (error) {
      if (isOurTrouble(error)) logFailure("OUR_ACCOUNT_WAS_REFUSED", error, { call: call[0].path });
      throw error;
    }
  }
}

function open(within?: number): Tsenta {
  const { TSENTA_API_KEY, TSENTA_API_URL } = env();
  return new PatientForASecond({
    apiKey: TSENTA_API_KEY,
    baseUrl: TSENTA_API_URL,
    // Someone is waiting for the answer, so give up well before the SDK's own minute and two retries.
    timeout: within ?? 25_000,
    maxRetries: within ? 0 : 1,
  });
}

/** Exported for its test. Everything else asks `serviceFor`. */
export function connect(personId: string, within?: number): Service {
  const tsenta = open(within);
  const member = `${personId}.me`;
  const customer = { customer: personId }; // so that each person has a request limit of their own
  const theirs = { ...customer, member };
  return {
    // Never a second try: it would count too against the searches everyone shares.
    searchJobs: (query) => tsenta.catalog.searchJobs(query, { ...customer, maxRetries: 0 }),
    job: (listingId) => tsenta.catalog.getJob(listingId, customer),
    // The one call without the customer: with one, the API counts and bills in another way than AIHawk does.
    apply: (body, ids) =>
      tsenta.applications.create({ ...body, mailSource: "tsenta_inbox", externalUserId: member }, { ...ids, member }),
    application: (applicationId) => tsenta.applications.get(applicationId, theirs),
    answer: (applicationId, answers) => tsenta.applications.answer(applicationId, { answers }, theirs),
    review: (applicationId, decision) => tsenta.applications.review(applicationId, decision, theirs),
    async createInbox(name) {
      const { address } = await tsenta.members.inbox.create(member, name, theirs);
      if (!address) throw new Error("An inbox was made, and its address was not in the answer.");
      return address;
    },
    message: (messageId) => tsenta.inbox.messages.get(messageId, theirs),
    deleteMember: () => tsenta.members.delete(member, theirs),
  };
}

/** The same: everything else asks `everyonesMail`. */
export async function readMail(cursor: string | null): Promise<MailPage> {
  const page = await open(BRIEFLY).inbox.messages.list({ limit: 100, ...(cursor && { cursor }) });
  const personOf = (member: string) => /^([\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12})\.me$/.exec(member)?.[1] ?? null;
  return { ...page, messages: page.messages.map((one) => ({ ...one, personId: personOf(one.externalUserId) })) };
}
