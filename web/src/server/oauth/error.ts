/** A refusal in the words of OAuth, for the app and not for the person: `code` is one of the names in RFC 6749 and 7591. */
export class OAuthError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}
