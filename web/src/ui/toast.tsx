"use client";

import { createContext, type ReactNode, useCallback, useContext, useRef, useState } from "react";
import { cx } from "./cx";
import { tellHawk } from "./mascot";
import { Mark } from "./status";

interface Said {
  id: number;
  words: string;
  bad: boolean;
}
const Say = createContext<(words: string, options?: { bad?: boolean }) => void>(() => {});

/** `const say = useSay(); say("Saved.")`. For what happened away from where the person is looking. */
export const useSay = () => useContext(Say);

export function Toasts({ children }: { children: ReactNode }) {
  const [shown, setShown] = useState<Said[]>([]);
  const next = useRef(0);
  const say = useCallback((words: string, { bad = false } = {}) => {
    next.current += 1;
    const id = next.current;
    if (bad) tellHawk("failed");
    // One at a time, or they pile up over what is written next. Only what went wrong stays beside it.
    setShown((all) => [...all.filter((one) => one.bad).slice(-2), { id, words, bad }]);
    setTimeout(() => setShown((all) => all.filter((one) => one.id !== id)), bad ? 9000 : 5000);
  }, []);
  return (
    <Say value={say}>
      {children}
      <div
        aria-live="polite"
        // Over the bar at the foot of a page, where one has it. On a wide screen in the corner, clear of a list on the left.
        className="pointer-events-none fixed inset-x-4 bottom-[calc(4.75rem+max(0.25rem,env(safe-area-inset-bottom)))] z-50 grid justify-items-center gap-2 lg:right-10 lg:bottom-12 lg:left-auto lg:justify-items-end lg:[body:has([data-foot])_&]:bottom-29"
      >
        {shown.map((one) => (
          <p
            key={one.id}
            className={cx(
              "sheet rise flex max-w-md gap-2.5 rounded-lg border px-4.5 py-3",
              one.bad ? "border-bad text-bad" : "border-ink",
            )}
          >
            <Mark tone={one.bad ? "failed" : "done"} />
            {one.words}
          </p>
        ))}
      </div>
    </Say>
  );
}
