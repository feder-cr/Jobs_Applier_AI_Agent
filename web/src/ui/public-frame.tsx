"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { type ReactNode, useEffect, useState } from "react";
import { REPOSITORY_URL, SUPPORT_EMAIL } from "@/site/config";
import { cx } from "./cx";
import { Mascot } from "./mascot";
import { ITEM } from "./shell";

/**
 * What is around a page for someone who is not in the app: the same side with the hawk, which is a bar on top of a
 * phone. `places` stand in it, and `corner` at the far end of that bar.
 */
export function Frame({
  hawk = true,
  places,
  corner,
  children,
}: {
  /** The start page has a hawk of its own, and one is enough. */
  hawk?: boolean;
  places?: ReactNode;
  corner?: ReactNode;
  children: ReactNode;
}) {
  // Not a link inside the app, because this also stands around a page that broke, and with it maybe what makes those work.
  const home = { href: "/", "aria-label": "AIHawk, home" };
  return (
    <div className="shell sheet flex min-h-dvh flex-col rounded-none lg:grid lg:grid-cols-[14.5rem_minmax(0,1fr)]">
      <a
        href="#main"
        className="-translate-y-20 fixed top-2 left-2 z-50 rounded-lg bg-go px-4 py-3 text-on-go focus:translate-y-0"
      >
        Skip to the page
      </a>
      <header className="room sticky top-0 z-30 flex h-(--bar) shrink-0 items-center justify-between border-rule border-b px-4 lg:hidden">
        <div className="flex h-full items-center gap-2">
          <Mascot small still className="h-12.5 w-auto self-end" />
          <a {...home} className="display flex min-h-11 items-center text-[1.625rem]">
            AIHawk
          </a>
        </div>
        {corner}
      </header>
      <aside className="room sticky top-0 flex h-dvh flex-col overflow-y-auto pb-3 pl-3 [scrollbar-width:none] max-lg:hidden">
        {/* The line it comes up from runs from edge to edge. */}
        {hawk && <Mascot className="mt-1.5 -ml-3 block h-auto w-58 shrink-0" />}
        <a {...home} className={cx("display w-fit shrink-0 pl-3", hawk ? "mt-2.5 text-d3" : "mt-6 text-[2.5rem]")}>
          AIHawk
        </a>
        {places}
      </aside>
      <div className="flex min-w-0 flex-1 flex-col border-rule lg:border-l">{children}</div>
    </div>
  );
}

/** The parts of the start page, by their id. */
const PARTS = [
  ["how", "How it works"],
  ["price", "Price"],
  ["terminal", "Connect"],
  ["questions", "Questions"],
] as const;

/** The pages anyone can open. */
export function PublicFrame({ signedIn, children }: { signedIn: boolean; children: ReactNode }) {
  const path = usePathname();
  const start = path === "/";
  const at = usePart(start);
  const into = signedIn ? { href: "/jobs", words: "Open AIHawk" } : { href: "/sign-in", words: "Sign in" };
  const inBar = "flex min-h-11 items-center px-2.5 hover:underline underline-offset-4 decoration-1";
  const parts = PARTS.map(([id, words]) => ({
    words,
    // Anywhere else, connecting is a page of its own.
    href: id === "terminal" && !start ? "/connect" : `/#${id}`,
    current: start ? at === id && ("location" as const) : id === "terminal" && path === "/connect" && ("page" as const),
  }));
  return (
    <Frame
      hawk={!start}
      places={
        <>
          <nav aria-label="Site" className="mt-4 grid gap-0.5">
            {parts.map(({ href, words, current }) => (
              <Link key={words} href={href} aria-current={current || undefined} className={ITEM}>
                {words}
              </Link>
            ))}
          </nav>
          <nav aria-label="More" className="mt-auto grid gap-0.5 pt-6">
            <a href={REPOSITORY_URL} className={ITEM}>
              GitHub
            </a>
            <Link href={into.href} className={ITEM}>
              {into.words}
            </Link>
          </nav>
        </>
      }
      corner={
        <nav aria-label="Site" className="-mr-2.5 flex">
          {parts.map(({ href, words }) => (
            <Link key={words} href={href} className={cx(inBar, "max-md:hidden")}>
              {words}
            </Link>
          ))}
          <Link href={into.href} aria-label={into.words} className={cx(inBar, "whitespace-nowrap")}>
            {/* The name is beside it, and a phone has no room for it twice. */}
            {signedIn ? <span className="sm:after:content-['_AIHawk']">Open</span> : into.words}
          </Link>
        </nav>
      }
    >
      {children}
    </Frame>
  );
}

/** Which part of the start page is being read. Its place in the side is then part of the page, as it is in the app. */
function usePart(start: boolean) {
  const [at, setAt] = useState<string>();
  useEffect(() => {
    if (!start) return;
    const top = (id: string) => document.getElementById(id)?.getBoundingClientRect().top;
    const look = () => {
      const atEnd = scrollY > 0 && scrollY + innerHeight >= document.documentElement.scrollHeight - 4;
      const reached = PARTS.map(([id]) => id).filter((id) => (top(id) ?? Number.POSITIVE_INFINITY) < 160);
      // The last parts of the page may all be in sight at once. Then it is the one that was asked for.
      const asked = PARTS.map(([id]) => id).find((id) => location.hash === `#${id}` && (top(id) ?? -1) >= 0);
      setAt(atEnd ? (asked ?? "questions") : reached.at(-1));
    };
    look();
    addEventListener("scroll", look, { passive: true });
    return () => removeEventListener("scroll", look);
  }, [start]);
  return at;
}

export function PublicFoot() {
  const link = "flex min-h-11 min-w-11 items-center underline-offset-4 decoration-1 hover:underline";
  return (
    <footer className="frame w-full text-sm">
      <div className="flex flex-wrap items-center justify-between gap-x-8 border-rule border-t py-3">
        <p className="py-2 text-muted">An open source project, started by Federico Elia.</p>
        <nav aria-label="Foot" className="flex flex-wrap gap-x-5">
          <a href={REPOSITORY_URL} className={cx(link, "lg:hidden")}>
            GitHub
          </a>
          <Link href="/terms" className={link}>
            Terms
          </Link>
          <Link href="/privacy" className={link}>
            Privacy
          </Link>
          <a href={`mailto:${SUPPORT_EMAIL}`} className={link}>
            {SUPPORT_EMAIL}
          </a>
        </nav>
      </div>
    </footer>
  );
}
