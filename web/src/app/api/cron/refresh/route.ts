import { ApiError } from "@/contract/errors";
import { sweepLinks } from "@/server/ai/link";
import { sweepTasks } from "@/server/ai/tasks";
import { refreshDue } from "@/server/applications/refresh";
import { sameSecret } from "@/server/crypto";
import { db } from "@/server/db";
import { finishDeletions } from "@/server/delete-data";
import { env } from "@/server/env";
import { publicRoute } from "@/server/http";
import { sweepKeys } from "@/server/keys";
import { later } from "@/server/later";
import { fetchNew } from "@/server/new-mail";
import { tellPeople } from "@/server/news";
import { sweepAgents } from "@/server/oauth/tokens";
import { settleOpen } from "@/server/purchases";

/** The answer comes within a minute. What AIs still have to do, and the emails, go on after it. */
export const maxDuration = 300;

/** Called every minute by the schedule in vercel.json. */
export const GET = publicRoute(async ({ request }) => {
  const { CRON_SECRET } = env();
  const sent = request.headers.get("authorization") ?? "";
  if (!CRON_SECRET || !sameSecret(sent, `Bearer ${CRON_SECRET}`)) {
    throw new ApiError(401, "unauthorized", "Only the schedule may call this.");
  }
  await db().query("DELETE FROM rate_limits WHERE ends_at < now()");
  await db().query("DELETE FROM sign_ins WHERE expires_at < now()");
  await db().query("DELETE FROM catalog WHERE ends_at < now()");
  await sweepKeys();
  await sweepAgents();
  await sweepLinks();
  await sweepTasks();
  // The mail first: it is one call, and reading applications can use up what the API lets us ask in a minute.
  await fetchNew();
  later("news_not_sent", tellPeople);
  const [read] = await Promise.all([refreshDue({ until: Date.now() + 40_000 }), finishDeletions(), settleOpen()]);
  return { read };
});
