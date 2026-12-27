"use client";

import { useEffect } from "react";
import { type Hint, KeyLine, useKeys } from "@/ui/keys";

const HINTS: Hint[] = [["j k", "next, previous mail"]];

/** Goes through the list by keyboard, and keeps the open mail in sight in it. */
export function MailKeys({ open }: { open?: string }) {
  const step = (by: 1 | -1) => {
    const links = [...document.querySelectorAll<HTMLAnchorElement>("[data-mail]")];
    const at = links.findIndex((link) => link.dataset.mail === open);
    links[Math.min(links.length - 1, Math.max(0, at + by))]?.click();
  };
  useKeys({ j: () => step(1), k: () => step(-1) });
  useEffect(() => {
    if (open) document.querySelector(`[data-mail="${CSS.escape(open)}"]`)?.scrollIntoView({ block: "nearest" });
  }, [open]);
  return <KeyLine hints={HINTS} />;
}
