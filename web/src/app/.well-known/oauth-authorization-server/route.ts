import { metadata, preflight } from "@/server/oauth/http";
import { authorizationServer } from "@/server/oauth/metadata";

export const dynamic = "force-dynamic";
export const GET = metadata(authorizationServer);
export const OPTIONS = preflight;
