// An app asks to be let in, and the person says yes or no on /oauth/authorize. What is wrong with the request itself is
// told to the app, but only at an address it gave before: anything else is told to the person, and leads nowhere.
import { ApiError } from "../../contract/errors";
import { hashSecret, randomSecret } from "../crypto";
import { db } from "../db";
import { type Client, mayAnswerTo, readClient } from "./clients";
import { issuer, mcpUrl } from "./metadata";

/** Longer ones do not survive the way through signing in. */
export const LONGEST_REQUEST = 3900;

export interface Asked {
  client: Client;
  redirectUri: string;
  state: string | null;
  challenge: string;
}

/** What the app asks for, or, when it asks wrongly, the address that tells it so. */
export async function readRequest(query: URLSearchParams, read = readClient): Promise<Asked | { refused: string }> {
  const one = (name: string) => {
    const [value, ...more] = query.getAll(name);
    if (more.length > 0) throw broken();
    return value ?? null;
  };
  const clientId = one("client_id");
  const redirectUri = one("redirect_uri");
  if (!clientId || !redirectUri || query.toString().length > LONGEST_REQUEST) throw broken();
  const client = await read(clientId);
  if (!mayAnswerTo(client, redirectUri)) {
    throw new ApiError(
      400,
      "invalid_redirect_uri",
      `${client.name} wants the answer sent to an address it did not name before, so AIHawk stopped here.`,
    );
  }

  const state = one("state");
  const refuse = (error: string, error_description: string) => ({
    refused: answer(redirectUri, { error, error_description, state }),
  });
  const challenge = one("code_challenge") ?? "";
  if (one("response_type") !== "code") return refuse("unsupported_response_type", "Only response_type=code is known.");
  if (one("code_challenge_method") !== "S256" || !/^[\w-]{43}$/.test(challenge)) {
    return refuse("invalid_request", "Send a code_challenge with code_challenge_method=S256.");
  }
  if (!query.getAll("resource").every(isOurs))
    return refuse("invalid_target", `The only resource here is ${mcpUrl()}.`);
  return { client, redirectUri, state, challenge };
}

const broken = () =>
  new ApiError(400, "invalid_request", "This link is not complete. Go back to the app and connect AIHawk again.");

export const isOurs = (resource: string) => URL.canParse(resource) && new URL(resource).href === mcpUrl();

/** The person said yes: a code the app can exchange once, within a minute. */
export async function letIn(personId: string, { client, redirectUri, state, challenge }: Asked): Promise<string> {
  const code = randomSecret();
  await db().query(
    `INSERT INTO oauth_codes (hash, person_id, client_id, client_name, redirect_uri, code_challenge, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, now() + interval '60 seconds')`,
    [hashSecret(code), personId, client.id, client.name, redirectUri, challenge],
  );
  return answer(redirectUri, { code, state });
}

export function turnAway({ redirectUri, state }: Asked): string {
  return answer(redirectUri, { error: "access_denied", error_description: "The person said no.", state });
}

/** Every answer says who it is from (RFC 9207), so that an app talking to several servers cannot mix them up. */
function answer(redirectUri: string, says: Record<string, string | null>): string {
  const url = new URL(redirectUri);
  for (const [name, value] of Object.entries({ ...says, iss: issuer() })) {
    if (value !== null) url.searchParams.set(name, value);
  }
  return url.href;
}
