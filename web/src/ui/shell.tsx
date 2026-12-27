"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { cx } from "./cx";
import { Dialog } from "./dialog";
import { Switch } from "./field";
import { Mascot, tellHawk } from "./mascot";
import { PLACES, type Place, under } from "./nav";
import { Drawn } from "./signs";
import { useSay } from "./toast";
import { useAct } from "./use-act";

function useHere() {
  const path = usePathname();
  return (href: string) => under(path, href);
}

function Waiting({ count, className }: { count: number; className?: string }) {
  if (count === 0) return null;
  return (
    <span className={cx("nums text-wait leading-none", className)}>
      {count}
      <span className="sr-only"> waiting for you</span>
    </span>
  );
}

const REST: Place[] = [
  { href: "/connect", label: "Connect an app" },
  { href: "/account", label: "Account" },
];

interface Dark {
  on: boolean;
  flip: () => void;
}

const page = () => document.documentElement;
const isDarkNow = () => page().dataset.look === "dark";
function whenLookChanges(changed: () => void) {
  const watch = new MutationObserver(changed);
  watch.observe(page(), { attributeFilter: ["data-look"] });
  return () => watch.disconnect();
}

/**
 * Dark mode. The page changes at once, and changes back if this browser could not keep it. Whether it is on is read from
 * the page itself, which also changes when it was switched in another tab and this one asks the server again.
 */
function useDark(startsDark: boolean): Dark {
  const on = useSyncExternalStore(whenLookChanges, isDarkNow, () => startsDark);
  const { busy, run } = useAct();
  const say = useSay();
  const show = (dark: boolean) => {
    if (dark) page().dataset.look = "dark";
    else delete page().dataset.look;
    // The browser's own bar around the page.
    const ground = getComputedStyle(page()).getPropertyValue("--ground").trim();
    document.querySelector("meta[name=theme-color]")?.setAttribute("content", ground);
  };
  const flip = async () => {
    if (busy) return;
    show(!on);
    const kept = await run<void>(async () =>
      (await fetch("/data/look", { method: "POST", body: JSON.stringify({ on: !on }) })).json(),
    );
    if (kept.ok) return;
    show(on);
    say(kept.message, { bad: true });
  };
  return { on, flip };
}

/** What is around everything in the app: the hawk and every place beside it, or at the foot of a phone. */
export function Shell({
  packs,
  waiting,
  startsDark,
  children,
}: {
  packs: ReactNode;
  waiting: number;
  startsDark: boolean;
  children: ReactNode;
}) {
  const dark = useDark(startsDark);
  // Reading a form has its own buttons at the foot of a phone, and one way back at the top. After it, all is as before.
  const reading = usePathname().endsWith("/review");
  const known = useRef(waiting);
  useEffect(() => {
    if (waiting > known.current) tellHawk("waiting");
    known.current = waiting;
  }, [waiting]);
  return (
    <div className="group/shell shell sheet min-h-dvh rounded-none max-lg:pb-20 lg:grid lg:grid-cols-[14.5rem_minmax(0,1fr)]">
      <a
        href="#main"
        className="-translate-y-20 fixed top-2 left-2 z-50 rounded-lg bg-go px-4 py-3 text-on-go focus:translate-y-0"
      >
        Skip to the page
      </a>
      <header className="room sticky top-0 z-30 flex h-(--bar) items-center justify-between border-rule border-b px-4 lg:hidden">
        <div className="flex h-full items-center gap-2">
          <Mascot small className="h-12.5 w-auto self-end" />
          <Link href="/jobs" className="display flex min-h-11 items-center text-[1.625rem]" aria-label="AIHawk, jobs">
            AIHawk
          </Link>
        </div>
        <Link href="/packs" className="nums flex min-h-11 min-w-11 items-center justify-end">
          {packs}
        </Link>
      </header>
      <Side packs={packs} waiting={waiting} dark={dark} />
      <div className="min-w-0 border-rule lg:border-l">{children}</div>
      <Thumbs
        waiting={waiting}
        dark={dark}
        className={reading ? "hidden max-lg:group-has-[[data-after]]/shell:flex" : "flex"}
      />
    </div>
  );
}

function Side({ packs, waiting, dark }: { packs: ReactNode; waiting: number; dark: Dark }) {
  return (
    <aside className="room sticky top-0 flex h-dvh flex-col overflow-y-auto pb-3 pl-3 [scrollbar-width:none] max-lg:hidden">
      {/* The line it comes up from runs from edge to edge. */}
      <Mascot className="mt-1.5 -ml-3 block h-auto w-58 shrink-0" />
      <div className="mt-2.5 flex shrink-0 items-center justify-between">
        <Link href="/jobs" className="display pl-3 text-d3" aria-label="AIHawk, jobs">
          AIHawk
        </Link>
        <button
          type="button"
          onClick={dark.flip}
          aria-pressed={dark.on}
          aria-label="Dark mode"
          title="Dark mode"
          className="-my-1 grid size-11 place-items-center rounded-lg text-muted hover:text-ink aria-pressed:text-ink"
        >
          <Drawn sign="dark" className="size-5" />
        </button>
      </div>
      <nav aria-label="Main" className="mt-4 grid gap-0.5">
        {PLACES.map((place) => (
          <Item key={place.href} place={place}>
            {place.waiting && <Waiting count={waiting} className="ml-auto" />}
          </Item>
        ))}
      </nav>
      <nav aria-label="More" className="mt-auto grid gap-0.5 pt-6">
        <Item place={{ href: "/packs", label: packs }} />
        {REST.map((place) => (
          <Item key={place.href} place={place} />
        ))}
        {/* The keys of a page put themselves here. */}
        <div id="keys-slot" className="min-h-11" />
      </nav>
    </aside>
  );
}

/** A place in the side. The one the person is in is black, and a line runs to it from the edge, as one runs to the hawk. */
export const ITEM =
  "relative flex min-h-11 items-center px-3 text-muted hover:text-ink aria-[current]:text-ink " +
  "aria-[current]:before:absolute aria-[current]:before:-left-3 aria-[current]:before:h-px aria-[current]:before:w-4.5 aria-[current]:before:bg-ink";

function Item({ place, children }: { place: { href: string; label: ReactNode }; children?: ReactNode }) {
  const current = useHere()(place.href);
  // The page is read ahead once the pointer is on its way there, so that it is there when it is pressed.
  const [near, setNear] = useState(false);
  return (
    <Link
      href={place.href}
      prefetch={near ? true : null}
      onPointerEnter={() => setNear(true)}
      onFocus={() => setNear(true)}
      aria-current={current ? "page" : undefined}
      className={cx(ITEM, "nums")}
    >
      {place.label}
      {children}
    </Link>
  );
}

function Thumbs({ waiting, dark, className }: { waiting: number; dark: Dark; className: string }) {
  const here = useHere();
  const path = usePathname();
  const [more, setMore] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: going somewhere closes the menu
  useEffect(() => setMore(false), [path]);
  const rest = [...PLACES.filter((place) => !place.thumb), { href: "/packs", label: "Packs" }, ...REST];
  const item =
    "relative flex min-h-14 flex-1 flex-col items-center justify-center gap-0.5 text-muted text-xs aria-[current]:text-ink " +
    "aria-[current]:before:absolute aria-[current]:before:inset-x-3 aria-[current]:before:-top-px aria-[current]:before:h-px aria-[current]:before:bg-ink";
  return (
    <>
      <nav
        aria-label="Main"
        className={cx(
          "room fixed inset-x-0 bottom-0 z-30 border-rule border-t px-1 pb-[max(0.25rem,env(safe-area-inset-bottom))] lg:hidden",
          className,
        )}
      >
        {PLACES.map(
          (place) =>
            place.thumb && (
              <Link
                key={place.href}
                href={place.href}
                aria-current={here(place.href) ? "page" : undefined}
                className={item}
              >
                <Drawn sign={place.thumb} className="size-6" />
                {place.label}
                {place.waiting && <Waiting count={waiting} className="absolute top-2 left-[calc(50%+1rem)] text-sm" />}
              </Link>
            ),
        )}
        <button
          type="button"
          onClick={() => setMore(true)}
          aria-current={rest.some((place) => here(place.href)) ? "page" : undefined}
          className={item}
        >
          <Drawn sign="more" className="size-6" />
          More
        </button>
      </nav>
      <Dialog open={more} onClose={() => setMore(false)} title="More">
        <nav aria-label="More" className="-mx-5">
          {rest.map((place) => (
            <Link
              key={place.href}
              href={place.href}
              onClick={() => setMore(false)}
              aria-current={here(place.href) ? "page" : undefined}
              className={cx(
                "relative flex min-h-13 items-center justify-between border-rule border-t px-5 text-lg text-muted hover:text-ink aria-[current]:text-ink",
                "aria-[current]:before:absolute aria-[current]:before:left-0 aria-[current]:before:h-px aria-[current]:before:w-3.5 aria-[current]:before:bg-ink",
              )}
            >
              {place.label}
              <Drawn sign="next" />
            </Link>
          ))}
        </nav>
        <div className="-mx-5 border-rule border-t px-5 pt-3 text-lg text-muted">
          <Switch checked={dark.on} onChange={dark.flip}>
            Dark mode
          </Switch>
        </div>
      </Dialog>
    </>
  );
}
