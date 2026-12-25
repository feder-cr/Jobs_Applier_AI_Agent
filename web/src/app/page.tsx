import type { Metadata } from "next";
import { backend } from "@/site/backend";
import { person } from "@/site/session";
import { Connect } from "@/ui/landing/connect";
import { Hero } from "@/ui/landing/hero";
import { How } from "@/ui/landing/how";
import { Price } from "@/ui/landing/price";
import { Questions } from "@/ui/landing/questions";
import { PublicFoot, PublicFrame } from "@/ui/public-frame";

export const metadata: Metadata = { alternates: { canonical: "/" } };

export default async function LandingPage() {
  const [me, offer] = await Promise.all([
    person().catch(() => null),
    // Without it the page opens all the same, only without the price.
    backend()
      .then((server) => server.offer())
      .catch(() => null),
  ]);
  const signedIn = me !== null;
  return (
    <PublicFrame signedIn={signedIn}>
      <div className="land">
        <main id="main" className="overflow-x-clip">
          <Hero signedIn={signedIn} offer={offer} />
          <div className="frame">
            <How />
            {offer && <Price offer={offer} />}
            <Connect />
            <Questions />
          </div>
        </main>
        <PublicFoot />
      </div>
    </PublicFrame>
  );
}
