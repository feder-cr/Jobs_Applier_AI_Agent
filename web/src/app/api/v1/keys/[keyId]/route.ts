import { route } from "@/server/http";

export const DELETE = route<{ keyId: string }>(({ me, params }) => me.revokeKey(params.keyId));
