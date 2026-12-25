"use client";

import { type ComponentProps, type ReactNode, useId } from "react";
import { cx } from "./cx";

/** What a control needs to be tied to its label, its hint and its error. */
export interface ControlProps {
  id: string;
  "aria-describedby"?: string;
  "aria-invalid"?: true;
}

export function Field({
  label,
  hint,
  error,
  optional,
  id: given,
  className,
  children,
}: {
  label: ReactNode;
  hint?: ReactNode;
  error?: string | null;
  optional?: boolean;
  id?: string;
  className?: string;
  children: (control: ControlProps) => ReactNode;
}) {
  const made = useId();
  const id = given ?? made;
  const described = cx(hint ? `${id}-hint` : null, error ? `${id}-error` : null);
  return (
    <div className={cx("min-w-0", className)}>
      <label htmlFor={id} className="mb-1.5 block">
        {label}
        {optional && <span className="text-muted"> (optional)</span>}
      </label>
      {children({ id, "aria-describedby": described || undefined, "aria-invalid": error ? true : undefined })}
      {error && <FieldError id={`${id}-error`}>{error}</FieldError>}
      {hint && (
        <p id={`${id}-hint`} className="mt-1.5 text-muted text-sm leading-snug">
          {hint}
        </p>
      )}
    </div>
  );
}

export function FieldError({ id, children }: { id?: string; children: ReactNode }) {
  return (
    <p id={id} className="mt-1.5 text-bad text-sm leading-snug">
      {children}
    </p>
  );
}

const BOX =
  "w-full rounded border border-edge bg-field px-3.5 text-base text-ink placeholder:text-muted hover:border-ink " +
  "focus-visible:border-wait focus-visible:outline-1 focus-visible:outline-offset-0 aria-invalid:border-bad disabled:border-rule disabled:text-muted";

export function TextInput({ className, ...rest }: ComponentProps<"input">) {
  return <input type="text" className={cx(BOX, "h-11", className)} {...rest} />;
}

/** Grows with what is in it. */
export function TextArea({ className, ...rest }: ComponentProps<"textarea">) {
  return (
    <textarea
      rows={3}
      className={cx(BOX, "field-sizing-content min-h-24 py-2.5 leading-normal", className)}
      {...rest}
    />
  );
}

export function Select({ className, children, ...rest }: ComponentProps<"select">) {
  return (
    <span className={cx("relative block", className)}>
      <select className={cx(BOX, "h-11 appearance-none pr-10")} {...rest}>
        {children}
      </select>
      <svg
        viewBox="0 0 12 12"
        className="pointer-events-none absolute top-1/2 right-3.5 size-3.5 -translate-y-1/2"
        aria-hidden="true"
      >
        <path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" />
      </svg>
    </span>
  );
}

const TICK =
  "peer size-5 shrink-0 appearance-none border border-edge bg-field hover:border-ink checked:border-go checked:bg-go";

export function Checkbox({ className, ...rest }: Omit<ComponentProps<"input">, "type">) {
  return (
    <span className={cx("relative inline-grid size-6 place-items-center", className)}>
      <input type="checkbox" className={cx(TICK, "rounded")} {...rest} />
      <svg
        viewBox="0 0 12 12"
        className="pointer-events-none absolute inset-0 m-auto hidden size-3.5 text-on-go peer-checked:block"
        aria-hidden="true"
      >
        <path
          d="M2 6.5l2.8 2.8L10 3.5"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </span>
  );
}

export function Radio(props: Omit<ComponentProps<"input">, "type">) {
  return (
    <span className="relative inline-grid size-6 place-items-center">
      <input type="radio" className={cx(TICK, "rounded-full")} {...props} />
      <span className="pointer-events-none absolute inset-0 m-auto hidden size-2 rounded-full bg-on-go peer-checked:block" />
    </span>
  );
}

/** A box or a dot with its words. The whole line can be pressed. */
export function Tick({
  children,
  hint,
  ...rest
}: Omit<ComponentProps<"input">, "type"> & { hint?: ReactNode; type?: "checkbox" | "radio" }) {
  const { type = "checkbox", ...input } = rest;
  const Box = type === "radio" ? Radio : Checkbox;
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control
    <label className="flex items-start gap-3 py-1.5 pointer-coarse:py-2.5">
      <span className="-ml-0.5 flex">
        <Box {...input} />
      </span>
      <span className="min-w-0">
        {children}
        {hint && <span className="block text-muted text-sm leading-snug">{hint}</span>}
      </span>
    </label>
  );
}

export function Switch({ children, hint, ...rest }: Omit<ComponentProps<"input">, "type"> & { hint?: ReactNode }) {
  return (
    <label className="flex items-start justify-between gap-6">
      <span className="min-w-0">
        <span>{children}</span>
        {hint && <span className="mt-0.5 block text-muted text-sm leading-snug">{hint}</span>}
      </span>
      <span className="relative -mt-0.5 inline-flex shrink-0">
        <input
          type="checkbox"
          role="switch"
          aria-checked={rest.checked}
          className="peer h-7 w-12 appearance-none rounded-full border border-edge bg-field transition-colors checked:border-go checked:bg-go"
          {...rest}
        />
        <span className="pointer-events-none absolute top-1.5 left-1.5 size-4 rounded-full bg-edge transition-transform peer-checked:translate-x-5 peer-checked:bg-on-go" />
      </span>
    </label>
  );
}
