"use client";

import { useEffect, useState } from "react";
import { roughly } from "@/site/words";

/** "3 h", kept true while the page is open. The exact time, in the person's own zone, shows on hover. */
export function When({ at, ago = false, className }: { at: string; ago?: boolean; className?: string }) {
  const [now, setNow] = useState(() => Date.now());
  const [exact, setExact] = useState<string>();
  useEffect(() => {
    setNow(Date.now());
    setExact(new Date(at).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" }));
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, [at]);
  const words = roughly(at, now);
  return (
    <time dateTime={at} title={exact} className={className} suppressHydrationWarning>
      {ago && words !== "now" && !/^[A-Z]/.test(words) ? `${words} ago` : words}
    </time>
  );
}

/** A date and time in the person's own zone. The server does not know the zone, so it is filled in by the browser. */
export function At({ at, className }: { at: string; className?: string }) {
  const [words, setWords] = useState(() =>
    new Date(at).toLocaleDateString("en-US", { month: "long", day: "numeric", timeZone: "UTC" }),
  );
  useEffect(() => {
    setWords(
      new Date(at).toLocaleString("en-US", { month: "long", day: "numeric", hour: "numeric", minute: "2-digit" }),
    );
  }, [at]);
  return (
    <time dateTime={at} className={className}>
      {words}
    </time>
  );
}
