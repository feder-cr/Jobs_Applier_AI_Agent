import { jobSearchInput } from "@/contract/schema";
import { readQuery, route } from "@/server/http";

export const GET = route(({ me, request }) => me.searchJobs(readQuery(request, jobSearchInput)));
