import { signInStartInput } from "@/contract/schema";
import { publicApi } from "@/server/api";
import { publicRoute, readJson } from "@/server/http";

const INVALID_EMAIL = {
  status: 400,
  code: "invalid_email",
  message: "This does not look like an email address. Check it and try again.",
};

export const POST = publicRoute(async ({ request, visitor }) => {
  const { email } = await readJson(request, signInStartInput, INVALID_EMAIL);
  return Response.json(await publicApi.startSignIn(email, visitor), { status: 202 });
});
