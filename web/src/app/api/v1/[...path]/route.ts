import { ApiError } from "@/contract/errors";
import { publicRoute } from "@/server/http";

const nothingHere = publicRoute(async () => {
  throw new ApiError(404, "not_found", "There is nothing at this address.");
});

export { nothingHere as DELETE, nothingHere as GET, nothingHere as PATCH, nothingHere as POST, nothingHere as PUT };
