import { type NextRequest, NextResponse } from "next/server";
import { contentPolicy } from "@/site/headers";

export function proxy(request: NextRequest) {
  const { pathname, search } = request.nextUrl;
  const nonce = Buffer.from(crypto.getRandomValues(new Uint8Array(16))).toString("base64");
  const policy = contentPolicy(nonce, { path: pathname, dev: process.env.NODE_ENV === "development" });
  const headers = new Headers(request.headers);
  // Next reads the nonce from here and puts it on its own scripts.
  headers.set("Content-Security-Policy", policy);
  // Where to come back to after signing in. Set here so that a visitor cannot send one of their own.
  headers.set("x-aihawk-path", pathname + search);
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("Content-Security-Policy", policy);
  return response;
}

export const config = {
  matcher: [
    "/((?!api/|logo/|mcp|\\.well-known|_next/static|_next/image|.*\\.(?:svg|png|ico|webp|woff2|txt|xml|pdf)$).*)",
  ],
};
