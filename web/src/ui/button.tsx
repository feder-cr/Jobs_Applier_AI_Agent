import Link from "next/link";
import type { ComponentProps, ReactNode } from "react";
import { cx } from "./cx";

const LOOK = {
  main: "border border-transparent bg-go text-on-go hover:bg-go-hover",
  plain: "border border-edge text-ink hover:border-ink hover:bg-hover",
  danger: "border border-current text-bad hover:bg-hover",
  quiet: "underline decoration-1 decoration-edge underline-offset-[5px] hover:text-wait hover:decoration-current",
};
const SIZE = {
  sm: "min-h-9 gap-2 text-sm pointer-coarse:min-h-11",
  md: "min-h-11 gap-2.5",
  lg: "min-h-12 gap-3 text-lg",
};
const PAD = { sm: "px-3", md: "px-4.5", lg: "px-6" };

/** What cannot be pressed now is only its words in a thin line. What is busy keeps its look: the press was heard. */
const OFF =
  "disabled:pointer-events-none disabled:border-rule disabled:bg-transparent disabled:text-muted disabled:decoration-rule " +
  "aria-disabled:not-aria-busy:border-rule aria-disabled:not-aria-busy:bg-transparent aria-disabled:not-aria-busy:text-muted";

interface Look {
  look?: keyof typeof LOOK;
  size?: keyof typeof SIZE;
}

export function buttonClass({ look = "plain", size = "md" }: Look, className?: string) {
  return cx(
    "press inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap rounded-lg",
    OFF,
    LOOK[look],
    SIZE[size],
    look === "quiet" ? "px-1.5 pointer-coarse:min-w-11" : PAD[size],
    className,
  );
}

type ButtonProps = ComponentProps<"button"> &
  Look & {
    /** Says that the press was heard. The words stay, so the button does not jump. */
    busy?: boolean;
    children: ReactNode;
  };

export function Button({ look, size, busy, className, children, type = "button", onClick, ...rest }: ButtonProps) {
  return (
    <button
      type={type}
      className={buttonClass({ look, size }, cx(busy && "relative", className))}
      // Not `disabled`, which would take the focus from it. This also holds back the form that it sends.
      onClick={busy ? (event) => event.preventDefault() : onClick}
      aria-disabled={busy || undefined}
      aria-busy={busy || undefined}
      {...rest}
    >
      {children}
      {busy && <span aria-hidden="true" className="working absolute inset-x-4 bottom-1.5 h-px bg-current" />}
    </button>
  );
}

export function ButtonLink({ look, size, className, ...rest }: ComponentProps<typeof Link> & Look) {
  return <Link className={buttonClass({ look, size }, className)} {...rest} />;
}
