"use client";

import { useState } from "react";
import type { AiPlan } from "@/contract/schema";
import { PLAN_NAMES } from "@/site/ai-work";
import { Button, ButtonLink } from "@/ui/button";
import { Command } from "@/ui/copy";
import { handFocus } from "@/ui/hand-focus";

type Line = { text: string; windows: boolean };

/** Phones and tablets, which have no terminal to paste anything in. */
const isHandheld = () => matchMedia("(pointer: coarse) and (hover: none)").matches;

/**
 * One big button. It copies the line that gets the terminal app and links this computer, and then says the one thing
 * left to do. The line is shown only when it could not be copied, or when the person asks for it. On a phone nothing is
 * copied, because the line belongs on a computer.
 */
export function ConnectPlan({
  plan,
  lines,
  again,
}: {
  plan: AiPlan;
  lines: { unix: string; windows: string };
  /** A computer has this plan already, so the button need not stand out, and the terminal may show no code. */
  again: boolean;
}) {
  const [line, setLine] = useState<Line | null>(null);
  const [step, setStep] = useState<"press" | "copied" | "shown" | "elsewhere">("press");
  // The button that was pressed goes, so the keyboard goes on to the next one, which is read out with what to do.
  const go = (to: typeof step) => handFocus(() => setStep(to), `#${plan} a`);
  const connect = async () => {
    if (isHandheld()) return go("elsewhere");
    const windows = /Windows/.test(navigator.userAgent);
    const text = windows ? lines.windows : lines.unix;
    setLine({ text, windows });
    try {
      await navigator.clipboard.writeText(text);
      go("copied");
    } catch {
      go("shown");
    }
  };
  const terminal = line?.windows ? "PowerShell" : "a terminal";
  const code = again ? "If it shows a code, type it here." : "It shows a code.";
  if (step === "press")
    return (
      <Button look={again ? "plain" : "main"} size="lg" onClick={connect}>
        Connect {PLAN_NAMES[plan]}
      </Button>
    );
  return (
    <div className="grid w-full max-w-[60ch] gap-4">
      <p id={`${plan}-next`} className="max-w-[44ch] text-lg leading-snug">
        {step === "elsewhere"
          ? "Open aihawk.app/ai on your computer and press Connect there. You can type the code here."
          : step === "copied"
            ? `Copied. Open ${terminal} on your computer, paste it and press Enter. ${code}`
            : `Paste this in ${terminal} on your computer, and press Enter. ${code}`}
      </p>
      {step === "shown" && line && <Command prompt={!line.windows}>{line.text}</Command>}
      <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
        <ButtonLink look="main" size="lg" href="/link" aria-describedby={`${plan}-next`}>
          Type the code
        </ButtonLink>
        {step === "copied" && (
          <Button look="quiet" onClick={() => go("shown")}>
            What did I copy?
          </Button>
        )}
      </div>
    </div>
  );
}
