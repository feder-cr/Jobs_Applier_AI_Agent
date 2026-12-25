import { route } from "@/server/http";

export const GET = route(async ({ me }) => ({ tailored: await me.resumes.tailored() }));
