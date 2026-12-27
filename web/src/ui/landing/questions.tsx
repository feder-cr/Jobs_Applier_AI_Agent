import Link from "next/link";
import type { ReactNode } from "react";
import { REPOSITORY_URL } from "@/site/config";
import { LandingPart } from "./part";

/** Asked before signing up, and answered with what is true also when it is not what sells. */
export function Questions() {
  return (
    <LandingPart id="questions" title="Before you give it your resume">
      <div className="-mt-4">
        <Question asks="What goes where?">
          <p>
            Your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms for
            you. The company gets its own form, as you read it, with the resume you chose. Your own AI gets your resume,
            the job and, for a form’s questions, your details, only when you ask it for something. An app you connect,
            such as Claude, can read what you have here until you disconnect it.
          </p>
          <p>
            You can erase all of it yourself, under Account. Companies keep what they already received. The rest is in
            the{" "}
            <Link href="/terms" className="link">
              terms
            </Link>{" "}
            and the{" "}
            <Link href="/privacy" className="link">
              privacy policy
            </Link>
            .
          </p>
        </Question>
        <Question asks="Where do companies write to me?">
          <p>
            To an address that AIHawk makes for you with your first application. You read their mail here, and AIHawk
            emails you when a company writes.
          </p>
        </Question>
        <Question asks="Does a company see anything before I say yes?">
          <p>
            Nothing is submitted until you approve. To fill in the form, AIHawk has to open it, and some companies’
            sites save a draft while you review it. If you decide not to send, that draft stays there, not submitted.
          </p>
        </Question>
        <Question asks="Do I have to read every form?">
          <p>
            No. You can switch the review off for the jobs on a list and say yes once, to that list. A few companies’
            forms cannot be shown beforehand. AIHawk tells you which, and you choose between sending without reading and
            leaving it.
          </p>
        </Question>
        <Question asks="What if an application fails?">
          <p>
            You see why, and it is not charged. Now and then a company’s site goes quiet at the last step. Then AIHawk
            says it may have arrived, and does not send it again.
          </p>
        </Question>
        <Question asks="Can it apply to every job?">
          <p>
            No. The search shows the ones it can apply to. Some companies ask for an account, a test or a document that
            only you can give. If that comes up, the application stops, says so, and is not charged.
          </p>
        </Question>
        <Question asks="Is it open source?">
          <p>
            AIHawk is an open source project, started by Federico Elia. This website and the terminal app are on{" "}
            <a href={REPOSITORY_URL} className="link">
              GitHub
            </a>
            , under the MIT license. The service behind them is not.
          </p>
        </Question>
        <Question asks="Do I need an AI of my own?">
          <p>
            No. Finding and applying work without any. If you bring one, it scores jobs, proposes answers and rewrites
            your resume for one job. That is the ChatGPT or Claude plan you already pay for, working on your own
            computer or through the connector. AIHawk takes nothing for it.
          </p>
          <p>
            A proposal may rephrase, reorder and leave out. AIHawk refuses one that adds an employer, a date, a number
            or a named tool your resume does not have. It cannot catch every claim, so you see each change, and nothing
            is used until you say so.
          </p>
        </Question>
        <Question asks="What if I have no PDF I am proud of?">
          <p>
            Build it here, from what your old one says. Four templates, all of them plain text underneath, so that the
            programs companies use can read them too. The resume can also wait until you find a job you want: to look,
            all it takes is your email.
          </p>
        </Question>
      </div>
    </LandingPart>
  );
}

function Question({ asks, children }: { asks: string; children: ReactNode }) {
  return (
    <details className="group border-rule border-t first:border-t-0">
      <summary className="flex min-h-14 list-none items-center justify-between gap-6 py-3 decoration-1 underline-offset-4 hover:underline [&::-webkit-details-marker]:hidden">
        {asks}
        <svg viewBox="0 0 24 24" className="size-5 shrink-0" aria-hidden="true">
          <g fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round">
            <path d="M4 12H20" />
            <path d="M12 4V20" className="group-open:hidden" />
          </g>
        </svg>
      </summary>
      <div className="grid max-w-[66ch] gap-3 pt-1 pb-7 text-muted">{children}</div>
    </details>
  );
}
