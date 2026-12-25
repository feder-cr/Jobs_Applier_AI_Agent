"use client";

import { type MouseEvent, useEffect, useRef } from "react";
import { cx } from "@/ui/cx";

let isByKey = false;
/** On what opens an application. Opened by keyboard, its title gets the focus, and the rows between are not walked. */
export const comesByKey = (event: MouseEvent) => {
  isByKey = event.detail === 0;
};
/** For what takes away the button that was pressed: the next title gets the focus, which would be lost. */
export const focusNextTitle = () => {
  isByKey = true;
};

/** Beside the list it stands on the line of the title there. */
export const TITLE = "display [overflow-wrap:anywhere] lg:flex lg:min-h-12 lg:items-center";

/** The name of what is open. Long names of jobs get smaller letters. */
export function Title({ children }: { children: string }) {
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (isByKey) title.current?.focus();
    isByKey = false;
  }, []);
  return (
    <h2 ref={title} tabIndex={-1} className={cx(TITLE, "outline-none", children.length > 48 ? "text-d4" : "text-d2")}>
      {children}
    </h2>
  );
}
