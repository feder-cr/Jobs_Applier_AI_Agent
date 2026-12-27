"use server";

import { z } from "zod";
import { aiTaskInput } from "@/contract/schema";
import { actAsPerson } from "../act";

export async function forgetComputer(input: { computerId: string }) {
  return actAsPerson(z.object({ computerId: z.string().min(1).max(200) }), input, (me, { computerId }) =>
    me.ai.forgetComputer(computerId),
  );
}

/** The person's computer takes it up from here, and the page polls for how it went. */
export async function startAiTask(input: z.input<typeof aiTaskInput>) {
  return actAsPerson(aiTaskInput, input, (me, asked) => me.ai.start(asked));
}
