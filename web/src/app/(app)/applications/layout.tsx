import { type ReactNode, Suspense } from "react";
import { cx } from "@/ui/cx";
import { Waiting } from "@/ui/empty";
import { Shape } from "../shape";
import { Beside } from "./beside";
import { LIST } from "./frame";
import { List } from "./list";

/** The list stays while the pages take turns beside it, so opening another one changes nothing on the left. */
export default function ApplicationsLayout({ children }: { children: ReactNode }) {
  return (
    <main id="main" className="lg:flex lg:h-dvh">
      <Beside
        list={
          <Suspense
            fallback={
              <div className={cx(LIST, "px-4 lg:px-5")}>
                <div className="flex h-18.25 items-center border-rule border-b">
                  <Shape className="h-9 w-48" />
                </div>
                <Waiting rows={8} label="Reading your applications" />
              </div>
            }
          >
            <List />
          </Suspense>
        }
      >
        {children}
      </Beside>
    </main>
  );
}
