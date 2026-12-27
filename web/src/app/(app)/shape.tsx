import { cx } from "@/ui/cx";

/** Something that is about to be here, as large as it will be. */
export function Shape({ className }: { className: string }) {
  return <span className={cx("working block max-w-full rounded bg-open", className)} aria-hidden="true" />;
}
