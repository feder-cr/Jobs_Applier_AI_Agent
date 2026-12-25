import { answersInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const POST = route<{ id: string }>(async ({ me, params, request }) =>
  me.answer(params.id, await readJson(request, answersInput)),
);
