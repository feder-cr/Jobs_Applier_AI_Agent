import { purchaseInput } from "@/contract/schema";
import { readJson, route } from "@/server/http";

export const GET = route(async ({ me }) => ({ purchases: await me.purchases() }));

export const POST = route(async ({ me, request }) =>
  Response.json(await me.startPurchase(await readJson(request, purchaseInput)), { status: 201 }),
);
