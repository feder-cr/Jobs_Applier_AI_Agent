import type { NextRequest } from "next/server";
import { ApiError } from "@/contract/errors";
import { readBytes } from "@/server/http";
import { findKey } from "@/server/keys";
import { countAgainst } from "@/server/limits";
import { LONGEST_REQUEST, letIn, readRequest, turnAway } from "@/server/oauth/authorize";
import { sameOrigin } from "@/site/origin";
import { SESSION_COOKIE } from "@/site/session";

/** The yes or no from the page at /oauth/authorize. Everything the app asked for is checked again, not taken from it. */
export async function POST(request: NextRequest): Promise<Response> {
  if (!sameOrigin(request.headers)) {
    return new Response("Open AIHawk in its own tab and try again.", { status: 403 });
  }
  const form = new URLSearchParams(Buffer.from(await readBytes(request, 4 * LONGEST_REQUEST)).toString());
  const query = new URLSearchParams(form.get("request") ?? "");
  const key = request.cookies.get(SESSION_COOKIE)?.value;
  const person = key ? await findKey(key, "person") : null;
  // Signed out meanwhile: the page sends them to sign in and back.
  if (!person) return seeOther(`/oauth/authorize?${query}`);
  try {
    await countAgainst("person", person.id);
    const asked = await readRequest(query);
    if ("refused" in asked) return seeOther(asked.refused);
    return seeOther(form.get("answer") === "allow" ? await letIn(person.id, asked) : turnAway(asked));
  } catch (error) {
    if (error instanceof ApiError) return seeOther(`/oauth/authorize?${query}`); // which says what is wrong
    throw error;
  }
}

const seeOther = (address: string) =>
  new Response(null, { status: 303, headers: { Location: address, "Cache-Control": "no-store" } });
