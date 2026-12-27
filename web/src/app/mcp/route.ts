import { answerAgent } from "@/server/mcp/server";
import { fromAnySite, preflight } from "@/server/oauth/http";

/** Preparing 25 applications can take a while. */
export const maxDuration = 300;

export const POST = fromAnySite(answerAgent);
export const GET = fromAnySite(answerAgent);
export const DELETE = fromAnySite(answerAgent);
export const OPTIONS = preflight;
