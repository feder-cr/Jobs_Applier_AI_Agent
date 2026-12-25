// Every reason the API documents has words of ours. The lists come from the SDK itself, so a new version of it that
// knows one more fails here.
import { expect, test } from "bun:test";
import { applyRefusal } from "../../contract/schema";
import { documented } from "../tsenta/fake";
import { failureWords, OUR_TROUBLE, refusalOf } from "./words";

const plain = (words: string) => {
  expect(words).toMatch(/^[A-Z].*\.$/);
  expect(words).not.toMatch(/[—!_]|undefined|null/);
};
const UNKNOWN = "This application was not taken, and nothing was sent.";

test("each reason a sent application can fail for", async () => {
  const reasons = await documented("FailureReason");
  expect(reasons.length).toBeGreaterThan(25);
  for (const reason of reasons) {
    const words = failureWords({ reason: reason as "job_closed", retryable: false });
    plain(words.message);
    if (reason !== "submission_failed") expect(words.message).not.toContain("did not say why");
    expect(words.reason).toBe(reason);
  }
});

test("a reason this version does not know is told in words of ours too", () => {
  const failure = { reason: "job_moved" as "job_closed", message: "Our worker could not go on.", retryable: true };
  expect(failureWords(failure)).toEqual({
    reason: "job_moved",
    message: "The company's site did not take this application and did not say why.",
    canRetry: true,
  });
});

test("what the form asked for is named", () => {
  const fields = ["Notice period", "Desired\u001b[31m salary"];
  const { message, canRetry } = failureWords({
    reason: "missing_candidate_fields",
    retryable: false,
    fields,
  });
  expect(message).toBe(
    "The company's form asks for something your details do not say. It is about: Notice period, Desired[31m salary.",
  );
  expect(canRetry).toBe(true);
});

test("each reason an application is not taken for", async () => {
  const codes =
    "already_applied application_held job_closed member_unavailable missing_fields invalid_candidate invalid_resume " +
    "unsupported_listing unsupported_job review_unsupported mailbox_not_configured inbox_not_created " +
    `inbox_address_mismatch application_deleted ${OUR_TROUBLE}`;
  for (const code of [...codes.split(" "), ...(await documented("JobUrlRefusal"))]) {
    const refusal = refusalOf(code);
    plain(refusal.message);
    expect(refusal.message).not.toBe(UNKNOWN);
    expect(applyRefusal.options).toContain(refusal.code);
  }
  expect(refusalOf("something_new")).toEqual({ code: "refused", message: UNKNOWN });
});
