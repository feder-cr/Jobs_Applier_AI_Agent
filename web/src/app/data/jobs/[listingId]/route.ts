import { dataFor } from "@/site/data";

export async function GET(_: Request, { params }: RouteContext<"/data/jobs/[listingId]">) {
  const { listingId } = await params;
  return dataFor((me) => me.job(listingId));
}
