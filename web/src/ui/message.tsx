import type { ReactNode } from "react";
import { Page, Top } from "./heading";

/** A page that says one thing, with what to do about it. */
export function Message({ title, children, action }: { title: string; children: ReactNode; action?: ReactNode }) {
  return (
    <Page>
      <Top title={title} />
      <div className="max-w-[64ch]">{children}</div>
      {action && <div className="mt-5 flex flex-wrap items-center gap-3">{action}</div>}
    </Page>
  );
}
