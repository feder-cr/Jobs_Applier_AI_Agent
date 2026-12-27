import type { NextRequest } from "next/server";
import { beginOpenRouter } from "@/server/ai/openrouter";
import { findKey } from "@/server/keys";
import { isFake } from "@/site/backend";
import { signInPath } from "@/site/next-param";
import { person as invented, SESSION_COOKIE, SESSION_OPTIONS } from "@/site/session";
import { OPENROUTER_COOKIE, seeOther } from "../shared";

/** A plain link leads here, and this to OpenRouter's own page. */
export async function GET(request: NextRequest): Promise<Response> {
  if (isFake()) {
    await (await invented())?.ai.setKey({ provider: "openrouter", key: "sk-or-v1-invented-w3Hn" });
    return seeOther("/ai?openrouter=connected");
  }
  const person = await findKey(request.cookies.get(SESSION_COOKIE)?.value ?? "", "person");
  if (!person) return seeOther(signInPath("/ai/openrouter/start"));
  const { url, kept } = beginOpenRouter(person);
  const response = seeOther(url);
  response.cookies.set(OPENROUTER_COOKIE, kept, { ...SESSION_OPTIONS, maxAge: 600 });
  return response;
}
