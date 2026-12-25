import { pageInput } from "@/contract/schema";
import { readQuery, route } from "@/server/http";

export const GET = route(({ me, request }) => me.inbox(readQuery(request, pageInput)));
