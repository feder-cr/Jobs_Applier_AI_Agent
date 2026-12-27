import type { ReactNode } from "react";
import type { Tone } from "@/site/words";
import { Mark } from "@/ui/status";

/** One thing that is connected: a key, a computer or an app. */
export function Row({
  tone,
  name,
  works,
  actions,
  children,
}: {
  tone: Tone;
  name: string;
  /** It is the one that does what is pressed on this website. */
  works?: boolean;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <li className="grid grid-cols-[1.5rem_minmax(0,1fr)] gap-x-3 gap-y-2 py-3 sm:grid-cols-[1.5rem_minmax(0,1fr)_auto]">
      <Mark tone={tone} className="size-6" />
      <div className="min-w-0">
        <p className="flex flex-wrap items-baseline gap-x-3 leading-snug [overflow-wrap:anywhere]">
          {name}
          {works && <span className="text-muted">Does the work here</span>}
        </p>
        <div className="text-muted text-sm">{children}</div>
      </div>
      {actions && <div className="flex items-center gap-2 max-sm:col-start-2">{actions}</div>}
    </li>
  );
}
