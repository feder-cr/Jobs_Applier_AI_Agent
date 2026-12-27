import type { ReactNode } from "react";
import { person } from "@/site/session";
import { PublicFoot, PublicFrame } from "@/ui/public-frame";

export default async function LegalLayout({ children }: { children: ReactNode }) {
  const signedIn = (await person().catch(() => null)) !== null;
  return (
    <PublicFrame signedIn={signedIn}>
      {children}
      <PublicFoot />
    </PublicFrame>
  );
}
