import { route } from "@/server/http";

export const GET = route(({ me }) => me.ai.status());
