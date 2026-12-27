import { cx } from "./cx";

// Drawn like the hawk: one weight, round ends, and as few lines as will do.
const SIGNS = {
  jobs: "M3.5 8.5H20.5V19.5H3.5ZM8.5 8V4.5H15.5V8",
  applications: "M4.5 4.5H19.5V19.5H4.5ZM8 12.4L11 15.4L16 9",
  inbox: "M3.5 5.5H20.5V18.5H3.5ZM4 6.5L12 13L20 6.5",
  more: "M4 7H20M4 12H20M4 17H20",
  plus: "M12 4.5V19.5M4.5 12H19.5",
  close: "M6 6L18 18M18 6L6 18",
  back: "M10.5 5.5L4 12L10.5 18.5M4.5 12H20",
  next: "M13.5 5.5L20 12L13.5 18.5M19.5 12H4",
  up: "M5.5 14.5L12 8L18.5 14.5",
  down: "M5.5 9.5L12 16L18.5 9.5",
  dark: "M20 14.2A8.2 8.2 0 1 1 9.8 4A6.6 6.6 0 0 0 20 14.2Z",
  out: "M9 5H19V15M18.5 5.5L5.5 18.5",
} as const;
export type Sign = keyof typeof SIGNS;

/** A small drawing beside words. It says nothing by itself: a button with only this in it needs an `aria-label`. */
export function Drawn({ sign, className }: { sign: Sign; className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={cx("size-[1.4em] shrink-0", className)}
      aria-hidden="true"
    >
      <path d={SIGNS[sign]} />
    </svg>
  );
}
