import { route } from "@/server/http";

export const GET = route<{ id: string }>(({ me, params }) => me.purchase(params.id));
