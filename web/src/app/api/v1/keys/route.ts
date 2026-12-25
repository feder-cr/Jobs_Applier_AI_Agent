import { route } from "@/server/http";

export const GET = route(async ({ me }) => ({ keys: await me.keys() }));
