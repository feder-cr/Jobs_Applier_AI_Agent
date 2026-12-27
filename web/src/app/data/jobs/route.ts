import type { NextRequest } from "next/server";
import { ApiError } from "@/contract/errors";
import { jobSearchInput } from "@/contract/schema";
import { dataFor } from "@/site/data";
import { askFor, readSearch } from "@/site/job-search";

/** The next page of a search. */
export async function GET(request: NextRequest) {
  const params = request.nextUrl.searchParams;
  const wanted = readSearch(params);
  const cursor = jobSearchInput.shape.cursor.safeParse(params.get("cursor") ?? undefined);
  return dataFor((me) => {
    if (!cursor.success) throw new ApiError(400, "invalid", "This list has moved on. Search again.");
    return me.searchJobs({ ...(wanted && askFor(wanted)), cursor: cursor.data });
  });
}
