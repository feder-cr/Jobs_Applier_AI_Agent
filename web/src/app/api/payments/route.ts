import { publicRoute, readBytes } from "@/server/http";
import { hear } from "@/server/purchases";

/** Where the payment company says that something happened. Anything but a 200 makes it say so again later. */
export const POST = publicRoute(async ({ request }) => {
  await hear(request.headers, await readBytes(request, 1024 * 1024));
  return { received: true };
});
