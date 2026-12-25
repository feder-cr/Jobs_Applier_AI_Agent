import { after } from "next/server";
import { logFailure } from "./log";

const running = new Set<Promise<void>>();

/** Work nobody waits for: it starts once the answer is out, and what goes wrong in it goes to the log. */
export function later(name: string, work: () => Promise<unknown>): void {
  const run = () => {
    const done = work()
      .then(
        () => {},
        (error) => void logFailure(name, error),
      )
      .finally(() => running.delete(done));
    running.add(done);
    return done;
  };
  try {
    after(run);
  } catch {
    void run(); // outside a request, as in a test, there is no answer to wait for
  }
}

/** For tests: resolves once nothing is running any more. */
export async function idle(): Promise<void> {
  while (running.size > 0) await Promise.all(running);
}
