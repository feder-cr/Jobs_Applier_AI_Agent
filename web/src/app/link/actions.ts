"use server";

import { cookies } from "next/headers";
import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { findLink } from "@/server/ai/link";
import { findKey } from "@/server/keys";
import { actAsPerson } from "@/site/act";
import { SESSION_COOKIE } from "@/site/session";

/** Which computer the typed code is for. The code is typed here and is in no address, so that a link cannot bring one. */
export async function findComputer(input: { code: string }) {
  return actAsPerson(z.object({ code: z.string().max(100) }), input, async (_, { code }) => {
    const person = await findKey((await cookies()).get(SESSION_COOKIE)?.value ?? "", "person");
    const found = person && (await findLink(person, code));
    if (!found) throw new ApiError(404, "code_expired", "This code is wrong or too old. Look at your terminal again.");
    const { askedAt, ...asked } = found;
    return { ...asked, minutes: Math.floor((Date.now() - askedAt.getTime()) / 60_000) };
  });
}
