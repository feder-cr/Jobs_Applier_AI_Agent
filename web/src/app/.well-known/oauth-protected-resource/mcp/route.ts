import { metadata, preflight } from "@/server/oauth/http";
import { protectedResource } from "@/server/oauth/metadata";

// Where RFC 9728 puts the metadata of a resource at /mcp. Some apps look only one level up.
export const dynamic = "force-dynamic";
export const GET = metadata(protectedResource);
export const OPTIONS = preflight;
