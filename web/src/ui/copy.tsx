"use client";

import { useState } from "react";
import { cx } from "./cx";

/** Copies what stands beside it. It is underlined like any link. */
export function CopyButton({ text, name = "Copy", className }: { text: string; name?: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      onClick={async () => {
        await navigator.clipboard.writeText(text);
        setCopied(true);
        setTimeout(() => setCopied(false), 2000);
      }}
      className={cx(
        "link relative shrink-0",
        "pointer-coarse:after:-inset-2.5 pointer-coarse:after:absolute", // more to press than there is to see
        className,
      )}
    >
      <span aria-live="polite">{copied ? "Copied" : name}</span>
    </button>
  );
}

/** A command to run, exactly as it is typed. A long line goes on below itself, set in, so that all of it can be read. */
export function Command({ children, prompt = true }: { children: string; prompt?: boolean }) {
  return (
    <div className="flex items-baseline gap-4 rounded border border-rule px-4 py-2.5">
      <pre className="min-w-0 flex-1 whitespace-pre-wrap text-xs leading-relaxed [overflow-wrap:anywhere]">
        {children.split("\n").map((line) => (
          <code key={line} className={cx("block", prompt && "pl-[2ch] -indent-[2ch]")}>
            {prompt && <span className="select-none">$ </span>}
            {line}
          </code>
        ))}
      </pre>
      {/* As wide as its longer word, so that nothing beside it moves when it is pressed. */}
      <CopyButton text={children} className="min-w-13 text-right text-sm" />
    </div>
  );
}
