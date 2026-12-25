"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";

/** Beside the list something is always open. A phone stays with the list. */
export function OpenFirst({ href }: { href: string }) {
  const router = useRouter();
  useEffect(() => {
    const wide = matchMedia("(min-width: 64rem)");
    const open = () => wide.matches && router.replace(href);
    open();
    wide.addEventListener("change", open);
    return () => wide.removeEventListener("change", open);
  }, [href, router]);
  return null;
}
