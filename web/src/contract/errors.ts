// Every refusal, whichever door it came through. `message` is written for the job seeker and can be shown as it is.
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    /** Extra facts for the client: triesLeft, fields, missing, questionId, retryAfterSeconds... */
    readonly extra: Record<string, unknown> = {},
  ) {
    super(message);
    this.name = "ApiError";
  }
}
