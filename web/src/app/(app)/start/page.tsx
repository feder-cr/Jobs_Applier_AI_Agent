import type { Metadata } from "next";
import Link from "next/link";
import { redirect } from "next/navigation";
import { countries } from "@/site/countries";
import { requirePerson } from "@/site/session";
import { currentStep, STEPS, type Step, summaryOf } from "@/site/start-steps";
import { ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { HawkLine } from "@/ui/hawk-line";
import { Page, Top } from "@/ui/heading";
import { Mark } from "@/ui/status";
import { FollowStep } from "./follow-step";
import { StepBody } from "./step-body";

export const metadata: Metadata = { title: "Set up" };

const NAMES: Record<Step, string> = {
  resume: "Your resume",
  details: "Your details",
};

/** The two things, a line each, with the one that is next open in its place. Then the jobs. */
export default async function StartPage({ searchParams }: PageProps<"/start">) {
  const me = await requirePerson();
  const [profile, { step }] = await Promise.all([me.profile(), searchParams]);
  const done = profile.ready;
  const current = currentStep(done, step);
  if (!current) redirect("/jobs");
  const waits = done.missing.length > 0;
  return (
    <Page>
      <FollowStep step={current} />
      <Top title="Set this up once">
        <p className="min-w-0 text-muted sm:flex-1">
          Every application needs these two things. They are kept as you go, so you can leave and come back.
        </p>
      </Top>
      <div className="relative">
        <ol className="border-rule border-b">
          {STEPS.map((one, at) => {
            const isOpen = current === one;
            const name = (
              <h2
                id={`step-${one}`}
                tabIndex={-1}
                className={cx("leading-snug outline-none", isOpen ? "display text-d4" : "text-lg")}
              >
                {NAMES[one]}
              </h2>
            );
            return (
              <li key={one} aria-current={isOpen ? "step" : undefined} className="border-rule border-t">
                <div className="flex min-h-15 items-center gap-4 py-2">
                  <span
                    data-line={isOpen ? "here" : at === 0 ? "first" : undefined}
                    className="grid w-7 shrink-0 justify-items-center"
                  >
                    {done[one] ? <Mark tone="done" className="size-7" /> : <b className="display text-d4">{at + 1}</b>}
                  </span>
                  {isOpen ? (
                    name
                  ) : (
                    <>
                      <div className="min-w-0 flex-1 items-baseline gap-x-4 sm:flex">
                        {name}
                        {done[one] && <p className="truncate text-muted">{summaryOf(one, profile)}</p>}
                      </div>
                      <Link href={`/start?step=${one}`} className="link flex min-h-11 items-center">
                        {done[one] ? "Change" : "Open"}
                        <span className="sr-only">: {NAMES[one]}</span>
                      </Link>
                    </>
                  )}
                </div>
                {isOpen && (
                  <div className="max-w-[63rem] pt-1 pb-7 sm:pl-11">
                    <StepBody step={one} profile={profile} countries={countries()} />
                  </div>
                )}
              </li>
            );
          })}
        </ol>
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3 pt-5">
          <ButtonLink href="/jobs">{waits ? "Look at jobs first" : "Find jobs"}</ButtonLink>
          {waits && <p>Looking costs nothing and needs none of this.</p>}
        </div>
        <HawkLine from="[data-line=first]" to="[data-line=here]" on={current} />
      </div>
    </Page>
  );
}
