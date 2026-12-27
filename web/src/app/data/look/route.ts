import { cookies } from "next/headers";
import { z } from "zod";
import { act } from "@/site/act";
import { DARK_COOKIE, DARK_OPTIONS } from "@/site/look";

/** Dark mode on or off, for this browser alone. Not an action: one that writes a cookie draws the page again, and what
 * someone was typing on it is gone. */
export async function POST(request: Request) {
  const input = await request.json().catch(() => undefined);
  const answer = await act(z.object({ on: z.boolean() }), input, async ({ on }) => {
    const jar = await cookies();
    if (on) jar.set(DARK_COOKIE, "1", DARK_OPTIONS);
    else jar.delete({ name: DARK_COOKIE, path: "/", secure: true });
  });
  return Response.json(answer, {
    headers: { "Cache-Control": "no-store", "Cross-Origin-Resource-Policy": "same-origin" },
  });
}
