import type { NextRequest } from "next/server";
import { finishOpenRouter } from "@/server/ai/openrouter";
import { findKey } from "@/server/keys";
import { signInPath } from "@/site/next-param";
import { SESSION_COOKIE, SESSION_OPTIONS } from "@/site/session";
import { OPENROUTER_COOKIE, seeOther } from "../shared";

/** Back from OpenRouter. The page at /ai says how it went: ?openrouter=connected, cancelled or failed. */
export async function GET(request: NextRequest): Promise<Response> {
  const person = await findKey(request.cookies.get(SESSION_COOKIE)?.value ?? "", "person");
  if (!person) return seeOther(signInPath("/ai"));
  const { searchParams } = request.nextUrl;
  const result = await finishOpenRouter(person, request.cookies.get(OPENROUTER_COOKIE)?.value, {
    state: searchParams.get("state"),
    code: searchParams.get("code"),
  });
  const response = seeOther(`/ai?openrouter=${result}`);
  response.cookies.set(OPENROUTER_COOKIE, "", { ...SESSION_OPTIONS, maxAge: 0 });
  return response;
}
