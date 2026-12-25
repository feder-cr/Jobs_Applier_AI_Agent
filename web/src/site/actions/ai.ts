"use server";

import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { type AiKeyInput, aiKeyInput, aiKeyProvider, aiTaskInput } from "@/contract/schema";
import { actAsPerson } from "../act";

/** The key goes to the server and never comes back: the answer has its last four characters. */
export async function saveAiKey(input: AiKeyInput) {
  return actAsPerson(z.object({ provider: aiKeyProvider, key: z.string() }), input, (me, typed) => {
    const read = aiKeyInput.safeParse(typed);
    // What does not fit is most often a whole sign-in, which is longer than any key.
    if (!read.success) {
      throw new ApiError(422, "not_a_key", "That is not a key. Copy it once more, with nothing before or after it.");
    }
    return me.ai.setKey(read.data);
  });
}

export async function removeAiKey(input: Pick<AiKeyInput, "provider">) {
  return actAsPerson(z.object({ provider: aiKeyProvider }), input, (me, { provider }) => me.ai.deleteKey(provider));
}

export async function forgetComputer(input: { computerId: string }) {
  return actAsPerson(z.object({ computerId: z.string().min(1).max(200) }), input, (me, { computerId }) =>
    me.ai.forgetComputer(computerId),
  );
}

/** The work itself runs after the answer, on the page this is called from: that page needs `maxDuration = 300`. */
export async function startAiTask(input: z.input<typeof aiTaskInput>) {
  return actAsPerson(aiTaskInput, input, (me, asked) => me.ai.start(asked));
}
