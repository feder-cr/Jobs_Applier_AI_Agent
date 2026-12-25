"use client";

import { Broken } from "@/ui/broken";
import { mono, sans, serif } from "@/ui/fonts";
import "./globals.css";

/** Stands in when the frame of every page is what failed. */
export default function GlobalError({ retry }: { error: unknown; retry: () => void }) {
  return (
    <html lang="en" className={`${sans.variable} ${serif.variable} ${mono.variable}`}>
      <body>
        <title>AIHawk</title>
        <Broken retry={retry} />
      </body>
    </html>
  );
}
