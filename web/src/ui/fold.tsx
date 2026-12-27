"use client";

import { type ReactNode, useEffect, useRef, useState } from "react";
import { cx } from "./cx";
import { COLUMNS } from "./heading";
import { Drawn } from "./signs";

/**
 * A part of a page in one line, its name and what matters about it, that opens in place. A link to its id opens it too,
 * from this page or another.
 */
export function Fold({
  id,
  title,
  says,
  open,
  children,
}: {
  id: string;
  title: string;
  says: ReactNode;
  /** It is open from the start, or opens once this says so. Only the person closes it: they may be in it. */
  open?: boolean;
  children: ReactNode;
}) {
  const box = useRef<HTMLDetailsElement>(null);
  const [first] = useState(open);
  useEffect(() => {
    if (open && box.current) box.current.open = true;
  }, [open]);
  useEffect(() => {
    const show = () => {
      if (window.location.hash !== `#${id}` || !box.current) return;
      box.current.open = true;
      box.current.scrollIntoView();
    };
    // Pressed a second time, a link changes nothing in the address, and still has to open what was closed since.
    const pressed = ({ target }: MouseEvent) => {
      const link = target instanceof Element ? target.closest("a") : null;
      if (link?.hash === `#${id}` && link.pathname === window.location.pathname && box.current) box.current.open = true;
    };
    show();
    window.addEventListener("hashchange", show);
    document.addEventListener("click", pressed, { capture: true });
    return () => {
      window.removeEventListener("hashchange", show);
      document.removeEventListener("click", pressed, { capture: true });
    };
  }, [id]);
  return (
    <details ref={box} id={id} open={first} className="group/fold border-rule border-t">
      <summary className="-mx-3 flex min-h-15 list-none items-center gap-4 rounded px-3 py-3 hover:bg-hover [&::-webkit-details-marker]:hidden">
        <div className={cx("min-w-0 flex-1 items-baseline", COLUMNS)}>
          <h2 className="text-lg leading-snug">{title}</h2>
          <span className="block text-muted leading-snug">{says}</span>
        </div>
        <Drawn sign="down" className="mr-1 size-5 group-open/fold:rotate-180" />
      </summary>
      <div className={cx("pt-1 pb-7", COLUMNS)}>
        <div className="min-w-0 lg:col-start-2">{children}</div>
      </div>
    </details>
  );
}
