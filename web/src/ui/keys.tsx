"use client";

import { useEffect, useEffectEvent, useState } from "react";
import { createPortal } from "react-dom";
import { Dialog } from "./dialog";

export function Kbd({ children }: { children: string }) {
  return (
    <kbd className="inline-grid h-6 min-w-6 place-items-center rounded-sm border border-current px-1.5 text-xs leading-none">
      {children}
    </kbd>
  );
}

const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement &&
  (target.isContentEditable || target.matches("textarea, select, input:not([type=checkbox], [type=radio])"));

/** Single keys for the whole page. They rest while the person types, or a dialog or a menu is open. */
export function useKeys(keys: Record<string, (event: KeyboardEvent) => void>) {
  const pressed = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || event.altKey || event.isComposing) return;
    const name = event.ctrlKey || event.metaKey ? `mod+${event.key}` : event.key;
    const work = keys[name];
    if (!work || document.querySelector("dialog[open], [popover=auto]:popover-open")) return;
    if (typing(event.target) && !name.startsWith("mod+")) return;
    work(event);
  });
  useEffect(() => {
    const listen = (event: KeyboardEvent) => pressed(event);
    window.addEventListener("keydown", listen);
    return () => window.removeEventListener("keydown", listen);
  }, []);
}

export type Hint = [keys: string, does: string];

/** The keys of a page. `?` shows them, and so does a line at the foot of the sidebar. */
export function KeyLine({ hints }: { hints: Hint[] }) {
  const [open, setOpen] = useState(false);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  useEffect(() => setSlot(document.getElementById("keys-slot")), []);
  useKeys({ "?": () => setOpen(true) });
  return (
    <>
      {slot &&
        createPortal(
          <button
            type="button"
            onClick={() => setOpen(true)}
            className="flex min-h-11 w-full items-center gap-2.5 px-3 text-muted hover:text-ink"
          >
            Keys <Kbd>?</Kbd>
          </button>,
          slot,
        )}
      <Dialog open={open} onClose={() => setOpen(false)} title="Keys">
        <dl className="grid grid-cols-[auto_1fr] items-center gap-x-6 gap-y-2.5">
          {[...hints, ["?", "this list"] as Hint].map(([keys, does]) => (
            <div key={does} className="contents">
              <dt className="flex gap-1">
                {keys.split(" ").map((key) => (
                  <Kbd key={key}>{key}</Kbd>
                ))}
              </dt>
              <dd className="first-letter:uppercase">{does}</dd>
            </div>
          ))}
        </dl>
      </Dialog>
    </>
  );
}
