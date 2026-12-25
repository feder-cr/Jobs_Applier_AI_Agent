import { aiKeyProvider } from "@/contract/schema";
import { check, route } from "@/server/http";

export const DELETE = route<{ provider: string }>(({ me, params }) =>
  me.ai.deleteKey(check(aiKeyProvider, params.provider)),
);
