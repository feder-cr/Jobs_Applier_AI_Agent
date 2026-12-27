"use client";

import { useState } from "react";
import { Button, ButtonLink } from "@/ui/button";
import { Command } from "@/ui/copy";

/**
 * One big button. It copies the line that gets the terminal app and links this computer, and then says the one thing
 * left to do. The line is shown only when it could not be copied.
 */
export function ConnectPlan({
  name,
  lines,
  again,
}: {
  name: string;
  lines: { unix: string; windows: string };
  /** A computer has this plan already, so the button need not stand out. */
  again: boolean;
}) {
  const [copied, setCopied] = useState<string | null>(null);
  const [shown, setShown] = useState<string | null>(null);
  const copy = async () => {
    const line = /Windows/.test(navigator.userAgent) ? lines.windows : lines.unix;
    try {
      await navigator.clipboard.writeText(line);
      setCopied(line);
    } catch {
      setShown(line);
    }
  };
  if (shown) {
    return (
      <div className="grid max-w-[60ch] gap-4">
        <p>Paste this in a terminal on your computer, and press Enter.</p>
        <Command>{shown}</Command>
        <ButtonLink look="main" size="lg" href="/link" className="w-fit">
          Type the code it shows
        </ButtonLink>
      </div>
    );
  }
  if (!copied) {
    return (
      <Button look={again ? "plain" : "main"} size="lg" onClick={copy}>
        {again ? "Connect another computer" : `Connect ${name}`}
      </Button>
    );
  }
  return (
    <div className="grid gap-4">
      <p role="status" className="max-w-[44ch] text-lg leading-snug">
        Copied. Open a terminal on your computer, paste it and press Enter. It shows a code.
      </p>
      <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
        <ButtonLink look="main" size="lg" href="/link">
          Type the code
        </ButtonLink>
        <Button look="quiet" onClick={() => setShown(copied)}>
          What did I copy?
        </Button>
      </div>
    </div>
  );
}
