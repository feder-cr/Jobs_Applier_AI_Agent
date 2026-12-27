import type { Metadata } from "next";
import { type ReactNode, Suspense } from "react";
import { isDark } from "@/site/look";
import { myAccount, person } from "@/site/session";
import { AiTasks } from "@/ui/ai-tasks";
import { PublicFoot, PublicFrame } from "@/ui/public-frame";
import { Shell } from "@/ui/shell";
import { Toasts } from "@/ui/toast";

export const metadata: Metadata = { robots: { index: false, follow: false } };

export default async function AppLayout({ children }: { children: ReactNode }) {
  const me = await person();
  if (!me) {
    return (
      <PublicFrame signedIn={false}>
        <div className="flex flex-1 flex-col *:grow">{children}</div>
        <PublicFoot />
      </PublicFrame>
    );
  }
  const listed = await me.applications({ limit: 1 }).catch(() => null);
  return (
    <Toasts>
      <AiTasks who={me.keyId}>
        <Shell
          startsDark={await isDark()}
          packs={
            <Suspense fallback="Packs">
              <Left />
            </Suspense>
          }
          waiting={listed?.counts.waiting ?? 0}
        >
          {children}
        </Shell>
      </AiTasks>
    </Toasts>
  );
}

/** Comes in later, so that no page waits for it. */
async function Left() {
  const left = (await myAccount())?.applicationsLeft.total;
  if (left === undefined) return "Packs";
  // In one piece: what it stands in is a flex box, which drops the spaces between its parts.
  return (
    <span>
      {left.toLocaleString("en-US")}
      {/* The bar of a phone has no room for the word. */}
      <span className="max-lg:sr-only">{left === 1 ? " application" : " applications"}</span> left
    </span>
  );
}
