import { aiKeyInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

// What does not fit is most often a whole sign-in, which is longer than any key.
const notAKey = {
  status: 422,
  code: "not_a_key",
  message: "That is not a key. A sign-in to Claude or ChatGPT does not work here: connect those to AIHawk instead.",
};

export const PUT = route(async ({ me, request }) => me.ai.setKey(await readJson(request, aiKeyInput, notAKey)));
