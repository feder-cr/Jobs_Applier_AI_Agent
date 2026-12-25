// What every route of /api/v1 shares: who is asking, reading what they sent, and answering in the contract's shapes.
// There are no CORS headers on purpose. The clients are terminals, servers and this site's own pages.
import { z } from "zod";
import type { PersonApi, Visitor } from "../contract/api";
import { ApiError } from "../contract/errors";
import { publicApi } from "./api";
import { visitorOf } from "./limits";
import { logFailure } from "./log";

const MAX_JSON_BYTES = 256 * 1024;

interface Call<Params> {
  request: Request;
  params: Params;
  visitor: Visitor;
}
type Handler<Params> = (request: Request, context: { params: Promise<Params> }) => Promise<Response>;

/**
 * A route that needs a key. The handler returns what the contract says: a plain value is sent as JSON, nothing as 204,
 * and a Response as it is, for a file or another status.
 */
export function route<Params extends object = object>(
  handler: (call: Call<Params> & { me: PersonApi }) => Promise<unknown>,
): Handler<Params> {
  return publicRoute<Params>(async (call) => {
    const key = /^Bearer +(\S+)$/i.exec(call.request.headers.get("authorization") ?? "")?.[1];
    const me = key ? await publicApi.signedIn(key) : null;
    if (!me) throw new ApiError(401, "signed_out", "You are signed out. Sign in to go on.");
    return handler({ ...call, me });
  });
}

/** A route anyone may call. */
export function publicRoute<Params extends object = object>(
  handler: (call: Call<Params>) => Promise<unknown>,
): Handler<Params> {
  return async (request, context) => {
    let response: Response;
    try {
      const answer = await handler({ request, params: await context.params, visitor: visitorOf(request.headers) });
      if (answer instanceof Response) response = answer;
      else response = answer === undefined ? new Response(null, { status: 204 }) : Response.json(answer);
    } catch (error) {
      response = refusal(error, request);
    }
    response.headers.set("Cache-Control", "no-store");
    return response;
  };
}

function refusal(error: unknown, request: Request): Response {
  if (error instanceof ApiError) {
    const { status, code, message, extra } = error;
    const headers = new Headers();
    if (typeof extra.retryAfterSeconds === "number") headers.set("Retry-After", String(extra.retryAfterSeconds));
    if (status === 401) headers.set("WWW-Authenticate", "Bearer");
    return Response.json({ ...extra, code, message }, { status, headers });
  }
  // The path has ids at most. The query can hold what someone searched for, so it stays out of the log.
  const errorId = logFailure("request_failed", error, {
    method: request.method,
    path: new URL(request.url).pathname,
  });
  return Response.json(
    { code: "unavailable", message: "AIHawk cannot do this right now. Try again in a minute.", errorId },
    { status: 503 },
  );
}

/** How a route refuses input that does not fit, when the contract names something better than `invalid_request`. */
interface Refusal {
  status: number;
  code: string;
  message: string;
}
const invalidRequest = {
  status: 400,
  code: "invalid_request",
  message: "Something in this request is missing or wrong. Check it and try again.",
};

/** Checks input against its shape in the contract. `fields` in the refusal says what is wrong, and where. */
export function check<Schema extends z.ZodType>(
  schema: Schema,
  input: unknown,
  { status, code, message }: Refusal = invalidRequest,
): z.output<Schema> {
  const read = schema.safeParse(input);
  if (read.success) return read.data;
  const fields = Object.fromEntries(read.error.issues.map((issue) => [issue.path.join("."), issue.message]));
  throw new ApiError(status, code, message, { fields });
}

export async function readJson<Schema extends z.ZodType>(
  request: Request,
  schema: Schema,
  refused: Refusal = invalidRequest,
): Promise<z.output<Schema>> {
  const text = Buffer.from(await readBytes(request, MAX_JSON_BYTES)).toString();
  let input: unknown;
  try {
    // Without NUL, which JSON can carry and Postgres cannot keep.
    input = JSON.parse(text || "{}", (_, value) => (typeof value === "string" ? value.replaceAll("\0", "") : value));
  } catch {
    throw new ApiError(400, "invalid_request", "This request is not JSON.");
  }
  return check(schema, input, refused);
}

/** Reads a query by its shape: a list takes a name as often as it comes, numbers and true or false are read as such. */
export function readQuery<Schema extends z.ZodObject>(request: Request, schema: Schema): z.output<Schema> {
  const query = new URL(request.url).searchParams;
  const input: Record<string, unknown> = {};
  for (const [name, field] of Object.entries(schema.shape)) {
    const values = query.getAll(name).filter((value) => value.trim() !== "");
    if (values.length === 0) continue;
    const type = field instanceof z.ZodOptional ? field.unwrap() : field;
    const value = values[0];
    if (type instanceof z.ZodArray) input[name] = values;
    else if (type instanceof z.ZodNumber) input[name] = Number(value);
    else if (type instanceof z.ZodBoolean) input[name] = value === "true" ? true : value === "false" ? false : value;
    else input[name] = value;
  }
  return check(schema, input);
}

/** Reads a body, of an answer too, and stops at the limit, whatever length it claims. */
export async function readBytes(
  request: Pick<Request, "headers" | "body">,
  limit: number,
  tooLarge = new ApiError(413, "too_large", "This is too large to send."),
): Promise<Uint8Array> {
  if (Number(request.headers.get("content-length")) > limit) throw tooLarge;
  const chunks: Uint8Array[] = [];
  let size = 0;
  for await (const chunk of request.body ?? []) {
    size += chunk.byteLength;
    if (size > limit) throw tooLarge;
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}
