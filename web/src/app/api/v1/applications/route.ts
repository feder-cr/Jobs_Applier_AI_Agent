import { applicationListInput, applyInput } from "@/contract/schema";
import { readJson, readQuery, route } from "@/server/http";

/** 25 jobs, four at a time, when each one takes its time. */
export const maxDuration = 300;

export const GET = route(({ me, request }) => me.applications(readQuery(request, applicationListInput)));

export const POST = route(async ({ me, request }) => me.apply(await readJson(request, applyInput)));
