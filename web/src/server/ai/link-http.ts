import { z } from "zod";
import { ApiError } from "../../contract/errors";
import { publicRoute } from "../http";
import { findKey, type Person } from "../keys";
import { requireOffered } from "./link";

type Call<Params> = Parameters<Parameters<typeof publicRoute<Params & object>>[0]>[0];

/** Open to any program, as long as the website offers this at all. */
export const linkRoute = <Params extends object = object>(handler: (call: Call<Params>) => Promise<unknown>) =>
  publicRoute<Params>(async (call) => {
    requireOffered();
    return handler(call);
  });

/** Only with the key of a linked computer, which opens nothing else. */
export const computerRoute = <Params extends object = object>(
  handler: (call: Call<Params> & { person: Person }) => Promise<unknown>,
) =>
  linkRoute<Params>(async (call) => {
    const key = /^Bearer +(\S+)$/i.exec(call.request.headers.get("authorization") ?? "")?.[1];
    const person = key ? await findKey(key, "computer") : null;
    if (!person) {
      throw new ApiError(401, "signed_out", "This computer is not linked any more. Run aihawk link again.");
    }
    return handler({ ...call, person });
  });

export const startInput = z.object({ device: z.string().trim().min(1).max(60) });
export const pollInput = z.object({ secret: z.string().min(1).max(100) });
const planState = z.enum(["ready", "signed_out", "limit"]);
/** `{ chatgpt }` is how a program spoke before there were two plans. */
export const helloInput = z.union([
  z.object({ tasksVersion: z.number().int(), plan: z.enum(["chatgpt", "claude"]), state: planState }),
  z
    .object({ tasksVersion: z.number().int(), chatgpt: planState })
    .transform(({ tasksVersion, chatgpt }) => ({ tasksVersion, plan: "chatgpt" as const, state: chatgpt })),
]);
export const resultInput = z.union([
  z.object({ output: z.record(z.string(), z.unknown()) }),
  z.object({ problem: z.enum(["signed_out", "limit", "failed"]) }),
]);

/** Where a request comes from, as Vercel sees it, for the person to recognize. */
export function placeOf(headers: Headers): string | null {
  const read = (name: string) => {
    try {
      return decodeURIComponent(headers.get(name) ?? "").slice(0, 60);
    } catch {
      return "";
    }
  };
  return [read("x-vercel-ip-city"), read("x-vercel-ip-country")].filter(Boolean).join(", ") || null;
}
