import { metadata, preflight } from "@/server/oauth/http";
import { protectedResource } from "@/server/oauth/metadata";

export const dynamic = "force-dynamic";
export const GET = metadata(protectedResource);
export const OPTIONS = preflight;
