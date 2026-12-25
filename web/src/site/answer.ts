import type { ApiError } from "@/contract/errors";

export interface Refusal {
  ok: false;
  code: string;
  /** Written for the person, ready to show. */
  message: string;
  extra: Record<string, unknown>;
}
export type Answer<T> = { ok: true; value: T } | Refusal;

export function refusal(code: string, message: string, extra: Record<string, unknown> = {}): Refusal {
  return { ok: false, code, message, extra };
}

/** Turns a refusal into a value. Next hides the words of thrown errors from the browser, and these are for the person. */
export async function attempt<T>(work: () => Promise<T>): Promise<Answer<T>> {
  try {
    return { ok: true, value: await work() };
  } catch (error) {
    if (isRefusal(error)) return refusal(error.code, error.message, error.extra);
    throw error;
  }
}

/** By its name: in development a page and a route each have their own copy of the class, and the invented backend is shared. */
const isRefusal = (error: unknown): error is ApiError => error instanceof Error && error.name === "ApiError";

/** For the browser: one of our own addresses under /data, which all answer like this. */
export async function readJson<T>(path: string, signal?: AbortSignal): Promise<Answer<T>> {
  const response = await fetch(path, { signal });
  return response.json();
}

/** Reads what the person waits for, also over a bad connection: again after a moment. Null when nothing ever came. */
export async function patiently<T>(read: () => Promise<Answer<T>>, waits = [1000, 3000]): Promise<Answer<T> | null> {
  for (const wait of waits) {
    const answer = await read().catch(() => null);
    if (answer?.ok) return answer;
    await new Promise((done) => setTimeout(done, wait));
  }
  return read().catch(() => null);
}
