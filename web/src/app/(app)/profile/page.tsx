import type { Metadata } from "next";
import Link from "next/link";
import { countries } from "@/site/countries";
import { requirePerson } from "@/site/session";
import { CopyButton } from "@/ui/copy";
import { HawkLine } from "@/ui/hawk-line";
import { Page, Part, Top } from "@/ui/heading";
import { DetailsForm } from "@/ui/profile/details-form";
import { ResumeCard } from "@/ui/profile/resume-card";
import { SearchForm } from "@/ui/profile/search-form";
import { Mark } from "@/ui/status";

export const metadata: Metadata = { title: "Profile" };

const MISSING = { resume: "your resume", details: "your details" };
const inWords = new Intl.ListFormat("en-US");

export default async function ProfilePage() {
  const me = await requirePerson();
  const { details, resume, search, mail, ready } = await me.profile();
  const { missing } = ready;
  /** What the part is for, and that it is what applying still waits for. */
  const hint = (words: string, part: keyof typeof MISSING) => (
    <>
      <p>{words}</p>
      {missing.includes(part) && (
        <p data-missing className="mt-1.5 flex w-fit items-center gap-2 text-base text-ink">
          <Mark tone="waiting" /> Still needed
        </p>
      )}
    </>
  );
  return (
    <Page>
      <Top title="Profile">
        <p className="text-muted">What goes into every application. Change it whenever you like.</p>
      </Top>
      <div className="relative">
        {missing.length > 0 && (
          <p className="wait relative z-10 -mx-(--side) -mb-px flex gap-3 px-(--side) py-2.5">
            <Mark tone="waiting" />
            <span>
              To apply, AIHawk still needs {inWords.format(missing.map((part) => MISSING[part]))}.{" "}
              <Link href="/start" className="link">
                Go through it step by step
              </Link>
            </span>
          </p>
        )}
        <Part id="resume" title="Resume" hint={hint("It goes along with every application.", "resume")}>
          <ResumeCard resume={resume} />
        </Part>
        <Part id="details" title="Details" hint={hint("What every company’s form asks for.", "details")}>
          {/* A new resume can fill in what was empty, and the form has to show it. */}
          <DetailsForm key={resume?.uploadedAt} details={details} countries={countries()} />
        </Part>
        <Part id="search" title="What you look for" hint="The search that Jobs opens with.">
          <SearchForm key={search.titles.join()} search={search} />
        </Part>
        <Part id="mail" title="Mail" hint="Where companies write to you.">
          {mail.address ? (
            <>
              <p className="flex flex-wrap items-baseline gap-x-3">
                <b className="min-w-0 [overflow-wrap:anywhere]">{mail.address}</b> <CopyButton text={mail.address} />
              </p>
              <p className="mt-1">
                What they write is in your{" "}
                <Link href="/inbox" className="link">
                  inbox
                </Link>
                .
              </p>
            </>
          ) : (
            <p>AIHawk makes an address for you with your first application.</p>
          )}
        </Part>
        {missing.length > 0 && <HawkLine from="#resume" to="[data-missing]" on={missing[0]} />}
      </div>
    </Page>
  );
}
