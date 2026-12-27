"use client";

import { useEffect, useLayoutEffect, useState } from "react";
import type { Answer } from "@/site/answer";
import { type Saved, Saver } from "@/site/saver";

const PAUSE = 500;

/**
 * Keeps what a person writes on the server: half a second after the last key, and at once when they leave the page or
 * the tab. `written` is all of it as one text, `save` sends it, and `flush` does so now.
 */
export function useAutosave(
  written: string,
  save: () => Promise<Answer<unknown>>,
  on = true,
): Saved & Pick<Saver, "flush"> {
  const [saved, setSaved] = useState<Saved>({ state: "", why: null });
  const [saver] = useState(() => new Saver({ written, save, on }, setSaved));
  useLayoutEffect(() => {
    saver.latest = { written, save, on };
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: each new text starts the wait again
  useEffect(() => {
    if (!on) return;
    if (saver.isDone) {
      setSaved((had) => (had.state === "" ? had : { state: "Saved", why: null }));
      return;
    }
    setSaved((had) => (had.why ? had : { state: "Saving", why: null }));
    const timer = setTimeout(saver.flush, PAUSE);
    return () => clearTimeout(timer);
  }, [written, on, saver]);
  useEffect(() => {
    // Leaving the tab may be the last thing the browser lets us hear.
    const hide = () => document.hidden && saver.flush();
    // A page closed in the middle of saving asks first, and is saved by the time it is answered.
    const ask = (event: BeforeUnloadEvent) => {
      if (saver.isDone) return;
      saver.flush();
      event.preventDefault();
    };
    document.addEventListener("visibilitychange", hide);
    window.addEventListener("beforeunload", ask);
    window.addEventListener("online", saver.flush);
    return () => {
      document.removeEventListener("visibilitychange", hide);
      window.removeEventListener("beforeunload", ask);
      window.removeEventListener("online", saver.flush);
      saver.flush();
    };
  }, [saver]);
  return { ...saved, flush: saver.flush };
}
