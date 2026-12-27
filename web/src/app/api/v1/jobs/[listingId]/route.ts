import { route } from "@/server/http";

export const GET = route<{ listingId: string }>(({ me, params }) => me.job(params.listingId));
