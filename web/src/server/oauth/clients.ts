// The apps that ask to be let in. One names itself with the address of a document it publishes, or registers first. A
// registration is not kept here: its client id is what it said, sealed, so there is nothing to flood and nothing to expire.
import { z } from "zod";
import { ApiError } from "../../contract/errors";
import { open, seal } from "../crypto";
import { logFailure } from "../log";
import { cleanLine } from "../text";
import { isDocumentUrl, readDocument } from "./document";
import { OAuthError } from "./error";

export interface Client {
  id: string;
  name: string;
  redirectUris: string[];
  /** The site whose document says who this is. Null when nobody but the app itself says so. */
  site: string | null;
}

const PURPOSE = "oauth-client";
const LONGEST_NAME = 50; // "<name> (MCP)" has to fit the name of a device

const names = z.object({
  client_name: z.string().optional(),
  redirect_uris: z.array(z.string().max(500)).min(1).max(20),
});
const documentShape = names.extend({
  client_id: z.string(),
  token_endpoint_auth_method: z.string().optional(),
  token_endpoint_auth_methods_supported: z.array(z.string()).optional(),
});

/** Dynamic registration, RFC 7591. Answers with what was taken: every app is a public client here. */
export function register(input: unknown) {
  const read = names.safeParse(input);
  if (!read.success) {
    const about =
      read.error.issues[0]?.path[0] === "redirect_uris" ? "invalid_redirect_uri" : "invalid_client_metadata";
    throw new OAuthError(about, "Send client_name and one to twenty redirect_uris as JSON.");
  }
  const redirectUris = read.data.redirect_uris.filter(canRedirectTo);
  if (redirectUris.length === 0) {
    throw new OAuthError("invalid_redirect_uri", "A redirect URI is https, or http on localhost or 127.0.0.1.");
  }
  const name = nameOf(read.data.client_name) ?? "An app";
  const id = seal(PURPOSE, "", JSON.stringify([name, redirectUris])).toString("base64url");
  if (id.length > 2000) throw new OAuthError("invalid_client_metadata", "This is too much to register.");
  return {
    client_id: id,
    client_id_issued_at: Math.floor(Date.now() / 1000),
    client_name: name,
    redirect_uris: redirectUris,
    grant_types: ["authorization_code", "refresh_token"],
    response_types: ["code"],
    token_endpoint_auth_method: "none",
  };
}

export async function readClient(id: string, read = readDocument): Promise<Client> {
  if (/^https?:/i.test(id)) return published(id, read);
  try {
    const [name, redirectUris] = JSON.parse(open(PURPOSE, "", Buffer.from(id, "base64url")).toString());
    return { id, name, redirectUris, site: null };
  } catch {
    throw new ApiError(400, "invalid_client", "AIHawk does not know this app. Remove AIHawk there and add it again.");
  }
}

async function published(id: string, read: (address: string) => Promise<unknown>): Promise<Client> {
  const unreadable = new ApiError(400, "invalid_client", "AIHawk cannot read what this app says about itself.");
  if (!isDocumentUrl(id)) throw unreadable;
  const document = await read(id).catch((error) => {
    logFailure("client_document_not_read", error, { host: new URL(id).host });
    return null;
  });
  const { data } = documentShape.safeParse(document);
  if (!data || data.client_id !== id) throw unreadable;
  // An app can list several ways to prove who it is, and name the one it likes best. It has to know ours, which is none.
  const ways = data.token_endpoint_auth_methods_supported ?? [data.token_endpoint_auth_method ?? "none"];
  if (!ways.includes("none")) throw unreadable;
  const site = new URL(id).host;
  return { id, name: nameOf(data.client_name) ?? site, redirectUris: data.redirect_uris.filter(canRedirectTo), site };
}

const nameOf = (name: string | undefined) => cleanLine(name ?? "").slice(0, LONGEST_NAME) || null;

export const isThisComputer = (url: URL) =>
  url.protocol === "http:" && ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname);

function canRedirectTo(address: string): boolean {
  const url = URL.canParse(address) ? new URL(address) : null;
  if (!url || address.includes("#") || url.username || url.password) return false;
  return url.protocol === "https:" || isThisComputer(url);
}

/**
 * The address to answer to, when it is one the app gave before, letter by letter. An app on the person's own computer
 * listens on whatever port is free, so there the port may be another one.
 */
export function mayAnswerTo({ redirectUris }: Client, address: string): boolean {
  if (!canRedirectTo(address)) return false;
  if (redirectUris.includes(address)) return true;
  const url = new URL(address);
  return isThisComputer(url) && redirectUris.some((known) => isThisComputer(new URL(known)) && sameButPort(known, url));
}

function sameButPort(known: string, url: URL): boolean {
  const other = new URL(known);
  other.port = url.port;
  return other.href === url.href;
}
