import type { NextRequest } from "next/server";
import { logoOf } from "@/server/logos";

/** The logo of the company at this web address. The lists of jobs say where it is, with the key it needs. */
export async function GET(request: NextRequest, { params }: { params: Promise<{ domain: string }> }) {
  return logoOf((await params).domain, request.nextUrl.searchParams.get("key") ?? "");
}
