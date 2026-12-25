import { profilePatchInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

const INVALID_DETAILS = {
  status: 422,
  code: "invalid_details",
  message: "Some of this does not fit. Check the marked fields.",
};

export const GET = route(({ me }) => me.profile());

export const PATCH = route(async ({ me, request }) =>
  me.updateProfile(await readJson(request, profilePatchInput, INVALID_DETAILS)),
);
