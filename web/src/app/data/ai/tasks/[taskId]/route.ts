import { dataFor } from "@/site/data";

/** Asking after a task that got lost also starts it again, which then runs here. */
export const maxDuration = 300;

export async function GET(_: Request, { params }: RouteContext<"/data/ai/tasks/[taskId]">) {
  const { taskId } = await params;
  return dataFor((me) => me.ai.task(taskId));
}
