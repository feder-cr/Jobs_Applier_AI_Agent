import { route } from "@/server/http";

export const DELETE = route<{ computerId: string }>(({ me, params }) => me.ai.forgetComputer(params.computerId));
