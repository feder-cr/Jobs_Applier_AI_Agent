import { NextResponse } from "next/server";

/** Holds what only the browser that went to OpenRouter knows, until it comes back. */
export const OPENROUTER_COOKIE = "__Host-aihawk-openrouter";

export const seeOther = (address: string): NextResponse =>
  new NextResponse(null, { status: 303, headers: { Location: address, "Cache-Control": "no-store" } });
