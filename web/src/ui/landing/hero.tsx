import type { Offer } from "@/contract/schema";
import { ButtonLink } from "../button";
import { Mascot } from "../mascot";
import { Demo } from "./demo";
import { Email } from "./email";

/** How thick the line of the hawk is, in the units of its drawing. */
const LINE = 4.5;

/** What it is in one look: the words, the hawk that comes up beside them, and under it the form it does, to be tried. */
export function Hero({ signedIn, offer }: { signedIn: boolean; offer: Offer | null }) {
  return (
    <section className="hero frame w-full">
      <h1 className="hero-title display">The hawk does the forms. You press send.</h1>
      <div className="hero-words">
        <p className="max-w-[34rem] text-balance text-lg leading-normal">
          AIHawk finds jobs that fit your resume and fills in each company’s own form. You read it, change what you
          like, and only then does it go.
        </p>
        {signedIn ? (
          <ButtonLink href="/jobs" look="main" size="lg" className="mt-6">
            Open AIHawk
          </ButtonLink>
        ) : (
          <Email />
        )}
        {offer && (
          <p className="mt-4 text-balance text-muted text-sm">
            Looking is free, and so are your first {offer.freeApplications} applications.
          </p>
        )}
      </div>
      <div className="hero-hawk">
        <Mascot line={LINE} className="block h-auto w-full" />
        <svg viewBox="0 -20 1365 836" className="hero-ground" aria-hidden="true">
          <path d="M973 800H30000" strokeWidth={LINE} className="stroke-thread" />
        </svg>
      </div>
      <Demo className="hero-form" />
    </section>
  );
}
