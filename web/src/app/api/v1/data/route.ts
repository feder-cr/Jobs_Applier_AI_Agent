import { route } from "@/server/http";

/** 202 while something of theirs is still being sent: the rest is deleted after that, by itself. */
export const DELETE = route(async ({ me }) => {
  const deleted = await me.deleteData();
  if (!deleted.done) return Response.json(deleted, { status: 202 });
});
