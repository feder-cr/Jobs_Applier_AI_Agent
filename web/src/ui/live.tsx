"use client";

import { useRouter } from "next/navigation";
import { useEffect, useRef } from "react";

/**
 * Asks the server for the page again while something on it is moving: after 3 s, then more slowly while nothing
 * changes, up to a minute. It rests while the tab is hidden and looks at once when the person comes back.
 * `version` is anything that differs when the page does.
 */
export function Live({ version, moving }: { version: string; moving: boolean }) {
  const router = useRouter();
  const wait = useRef(3000);
  const seen = useRef(version);
  useEffect(() => {
    if (seen.current !== version) wait.current = 3000;
    seen.current = version;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const next = () => {
      clearTimeout(timer);
      if (document.hidden || !moving) return;
      timer = setTimeout(() => {
        wait.current = Math.min(wait.current * 1.4, 60_000);
        router.refresh();
        next();
      }, wait.current);
    };
    const back = () => {
      if (!document.hidden) {
        wait.current = 3000;
        router.refresh();
      }
      next();
    };
    next();
    document.addEventListener("visibilitychange", back);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", back);
    };
  }, [version, moving, router]);
  return null;
}
