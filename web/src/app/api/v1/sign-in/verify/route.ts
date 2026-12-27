import { z } from "zod";
import { ApiError } from "@/contract/errors";
import { signInVerifyInput } from "@/contract/schema";
import { publicApi } from "@/server/api";
import { publicRoute, readJson } from "@/server/http";

const input = signInVerifyInput.extend({
  acceptTerms: signInVerifyInput.shape.acceptTerms.or(z.literal(false)).optional(),
});

export const POST = publicRoute(async ({ request, visitor }) => {
  const { acceptTerms, ...rest } = await readJson(request, input);
  if (!acceptTerms) throw new ApiError(400, "terms_not_accepted", "Accept the terms to go on.");
  return publicApi.verifySignIn({ ...rest, acceptTerms }, visitor);
});
