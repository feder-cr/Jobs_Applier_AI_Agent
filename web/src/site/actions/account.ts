"use server";

import { cookies } from "next/headers";
import { z } from "zod";
import { purchaseInput } from "@/contract/schema";
import { act, actAsPerson } from "../act";
import { DELETE_WORDS } from "../config";
import { DARK_COOKIE, DARK_OPTIONS } from "../look";
import { SESSION_COOKIE } from "../session";

export async function signOut() {
  return actAsPerson(z.undefined(), undefined, async (me) => {
    try {
      await me.revokeKey("current");
    } finally {
      // Whatever the server says, this browser forgets the key.
      (await cookies()).delete({ name: SESSION_COOKIE, path: "/", secure: true });
    }
  });
}

/** Dark mode on or off, for this browser alone. */
export async function setDark(input: { on: boolean }) {
  return act(z.object({ on: z.boolean() }), input, async ({ on }) => {
    const jar = await cookies();
    if (on) jar.set(DARK_COOKIE, "1", DARK_OPTIONS);
    else jar.delete({ name: DARK_COOKIE, path: "/", secure: true });
  });
}

/** Signs another device or agent out. */
export async function revokeKey(input: { keyId: string }) {
  return actAsPerson(z.object({ keyId: z.string().min(1).max(200) }), input, (me, { keyId }) => me.revokeKey(keyId));
}

export async function deleteData(input: { typed: string }) {
  const agreed = z.object({ typed: z.string().trim().toLowerCase().pipe(z.literal(DELETE_WORDS)) });
  return actAsPerson(agreed, input, (me) => me.deleteData());
}

/** Starts a purchase. Nothing is paid here: the answer has the address of the checkout. */
export async function startPurchase(input: z.input<typeof purchaseInput>) {
  return actAsPerson(purchaseInput.pick({ applications: true }), input, async (me, { applications }) => {
    const { checkoutUrl } = await me.startPurchase({ applications });
    return { checkoutUrl };
  });
}
