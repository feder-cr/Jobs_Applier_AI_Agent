"use client";

import { type MouseEvent, type ReactNode, useRef, useState } from "react";
import { cx } from "./cx";
import type { ControlProps } from "./field";

export function Chip({
  children,
  onRemove,
  name,
}: {
  children: ReactNode;
  onRemove?: (event: MouseEvent) => void;
  name?: string;
}) {
  return (
    <span className="inline-flex h-8.5 max-w-full items-center rounded border border-rule pl-3 pointer-coarse:h-10">
      <span className={cx("truncate", !onRemove && "pr-3")}>{children}</span>
      {onRemove && (
        <button
          type="button"
          onClick={onRemove}
          aria-label={`Remove ${name ?? children}`}
          className="relative grid h-full w-8 shrink-0 place-items-center rounded hover:bg-hover pointer-coarse:w-10 pointer-coarse:after:absolute pointer-coarse:after:-inset-0.5"
        >
          <svg viewBox="0 0 10 10" className="size-2.5" aria-hidden="true">
            <path d="M1 1l8 8M9 1L1 9" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" />
          </svg>
        </button>
      )}
    </span>
  );
}

/** The single ones in what was typed or pasted. */
export function separate(text: string, { commas, longest }: { commas: boolean; longest?: number }): string[] {
  return text
    .split(ends(commas))
    .map((one) => one.trim().slice(0, longest).trim())
    .filter((one) => one.length > 1);
}
const ends = (commas: boolean) => (commas ? /[,\n]/ : /[;\n]/);

/**
 * Several words or phrases in one box. Enter or a comma keeps one, Backspace in an empty box takes the last one back.
 * With `commas` false a comma is part of what is typed, as in "Austin, TX" or "Example, Inc.".
 */
export function ChipsInput({
  control,
  value,
  onChange,
  max,
  longest = 120,
  placeholder,
  commas = true,
  className,
  inputId,
}: {
  control?: ControlProps;
  value: string[];
  onChange: (value: string[]) => void;
  max: number;
  /** Letters in one of them. */
  longest?: number;
  placeholder: string;
  commas?: boolean;
  className?: string;
  inputId?: string;
}) {
  const [typed, setTyped] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const keep = (text: string) => {
    const added = separate(text, { commas, longest }).filter(
      (one) => !value.some((had) => had.toLowerCase() === one.toLowerCase()),
    );
    setTyped("");
    if (added.length > 0) onChange([...value, ...new Set(added)].slice(0, max));
  };
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: a press beside the text is a press on the text, for the mouse only
    // biome-ignore lint/a11y/useKeyWithClickEvents: the keyboard reaches the input itself
    <div
      onClick={(event) => event.target === event.currentTarget && input.current?.focus()}
      className={cx(
        "flex min-h-11 flex-wrap items-center gap-1.5 rounded border border-edge bg-field p-1 text-ink hover:border-ink",
        "focus-within:border-wait focus-within:outline-1 focus-within:outline-wait",
        className,
      )}
    >
      {value.map((one) => (
        <Chip
          key={one}
          name={one}
          onRemove={(event) => {
            onChange(value.filter((other) => other !== one));
            // The button goes with its word. By keyboard the focus stays in the box; a finger is spared the keyboard.
            if (event.detail === 0) input.current?.focus();
          }}
        >
          {one}
        </Chip>
      ))}
      <input
        ref={input}
        {...control}
        id={control?.id ?? inputId}
        value={typed}
        disabled={value.length >= max}
        placeholder={value.length >= max ? "" : placeholder}
        maxLength={longest}
        enterKeyHint="done"
        onChange={(event) =>
          ends(commas).test(event.target.value) ? keep(event.target.value) : setTyped(event.target.value)
        }
        onPaste={(event) => {
          // A box of one line would run pasted lines together.
          const pasted = event.clipboardData.getData("text");
          if (!pasted.trim().includes("\n")) return;
          event.preventDefault();
          keep(typed + pasted);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.nativeEvent.isComposing) {
            event.preventDefault();
            keep(typed);
          }
          if (event.key === "Backspace" && !typed && value.length > 0) onChange(value.slice(0, -1));
        }}
        onBlur={() => keep(typed)}
        className={cx(
          value.length > 0 ? "min-w-14" : "min-w-28",
          "h-8.5 flex-1 bg-transparent px-2 outline-none placeholder:text-muted disabled:hidden pointer-coarse:-my-0.5 pointer-coarse:h-11",
        )}
      />
    </div>
  );
}
