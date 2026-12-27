import type { ReactNode } from "react";
import type { Job, JobDetail } from "@/contract/schema";
import { statusWords, whereWords } from "@/site/words";
import { Button, ButtonLink, buttonClass } from "@/ui/button";
import { CompanyLogo } from "@/ui/company-logo";
import { cx } from "@/ui/cx";
import { Waiting } from "@/ui/empty";
import { Checkbox } from "@/ui/field";
import { Prose } from "@/ui/prose";
import { Fact } from "@/ui/signs";
import { Mark, ScoreBar, Status } from "@/ui/status";
import { When } from "@/ui/when";
import { TailorButton, Tailored } from "./tailor-resume";

interface Doing {
  job: Job;
  picked: boolean;
  /** Something is picked, so the one filled button is the one under the list. */
  anyPicked: boolean;
  onPick: () => void;
  onPrepare: () => void;
}

/** What can be done with the job now. Beside its text on a wide screen, at the foot of a phone. */
export function JobActions({ job, picked, anyPicked, onPick, onPrepare, className }: Doing & { className?: string }) {
  const applied = job.application;
  const look = anyPicked ? "plain" : "main";
  if (applied) {
    const app = { status: applied.status, review: true, confirmed: null };
    const waits = statusWords(app).tone === "waiting";
    const href = `/applications/${applied.applicationId}`;
    return (
      <div className={cx("flex flex-wrap items-center justify-between gap-x-5 gap-y-3", className)}>
        {waits ? (
          <span className="display flex items-center gap-2.5 text-d5 text-wait">
            <Mark tone="waiting" className="size-6" /> {statusWords(app).words}
          </span>
        ) : (
          <Status app={app} className="text-lg" />
        )}
        {waits ? (
          <ButtonLink look={look} href={applied.status === "needs_review" ? `${href}/review` : href}>
            {applied.status === "needs_review" ? "Read the form" : "Answer them"}
          </ButtonLink>
        ) : (
          <ButtonLink href={href}>Open the application</ButtonLink>
        )}
      </div>
    );
  }
  return (
    <div className={cx("flex items-center gap-3 max-[22.5rem]:gap-2", className)}>
      <Button look={look} onClick={onPrepare} className="max-[22.5rem]:px-3 max-lg:flex-1">
        {anyPicked ? "Prepare only this" : "Prepare application"}
      </Button>
      {/* biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control */}
      <label className="flex min-h-11 select-none items-center gap-2 px-1.5">
        <Checkbox checked={picked} onChange={onPick} />
        {picked ? "Picked" : "Pick"}
      </label>
    </div>
  );
}

/** Everything about one job. `job` is the line from the list at once; `detail` follows when it has been read. */
export function JobDetails({
  job,
  detail,
  problem,
  ai,
  noResume,
  actions,
}: {
  job: Job;
  detail: JobDetail | null;
  problem: string | null;
  ai: boolean;
  noResume: boolean;
  /** Left out in the sheet of a phone, which has them at its foot and the company on top. */
  actions?: ReactNode;
}) {
  const { place, way } = whereWords(job);
  const page = (className: string) => (
    <a href={job.url} target="_blank" rel="noopener noreferrer" className={className}>
      Company’s page
    </a>
  );
  return (
    <article className="max-w-[56rem]">
      {actions && (
        <div className="mb-4 flex items-center gap-3.5">
          <CompanyLogo company={job.company} logo={job.logo} className="size-13 text-lg" />
          <p className="min-w-0 leading-snug">
            <span className="block">{job.company}</span>
            {page("link relative text-sm pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5")}
          </p>
        </div>
      )}
      <h2
        id={actions ? "job-title" : undefined}
        tabIndex={-1}
        className={cx("display outline-none", job.title.length > 60 ? "text-d3 lg:text-d4" : "text-d2")}
      >
        {job.title}
      </h2>
      <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1.5 *:flex *:max-w-full">
        {place && (
          <li>
            <Fact sign="place">{place}</Fact>
          </li>
        )}
        {job.workplace && (
          <li>
            <Fact sign={job.workplace}>{way}</Fact>
          </li>
        )}
        {job.employment && (
          <li>
            <Fact sign="jobs">{job.employment}</Fact>
          </li>
        )}
        {job.salary && (
          <li className="nums">
            <Fact sign="pay">{job.salary}</Fact>
          </li>
        )}
        {job.postedAt && (
          <li>
            <Fact sign="time">
              Posted <When at={job.postedAt} ago />
            </Fact>
          </li>
        )}
      </ul>
      {job.locations.length > 1 && <p className="mt-1 text-muted">{job.locations.join("; ")}</p>}
      <div className="mt-4 flex flex-wrap items-center gap-3 max-[22.5rem]:gap-x-1.5">
        {actions}
        {!job.application && !detail?.tailoredResume && (
          <TailorButton listingId={job.listingId} ai={ai} disabled={!detail} />
        )}
        {!actions && page(buttonClass({ look: "quiet" }, "-ml-1.5"))}
      </div>
      {job.score && (
        <p className="mt-5 flex max-w-[46rem] items-start gap-3">
          <ScoreBar score={job.score} className="mt-0.5" />
          <span>
            <b>Fits {job.score.value} of 5.</b> {job.score.reason}{" "}
            <span className="text-muted">Judged by your AI.</span>
          </span>
        </p>
      )}
      <Tailored
        listingId={job.listingId}
        state={detail?.tailoredResume ?? null}
        waits={!job.application || job.application.status === "needs_review"}
        noResume={noResume}
      />
      <div className="mt-5 border-rule border-t pt-5">
        {detail?.description && <Prose text={detail.description} />}
        {detail && !detail.description && (
          <p className="text-muted">The company gave no text for this job here. Its own page has more.</p>
        )}
        {problem && <p className="text-bad">{problem}</p>}
        {!detail && !problem && <Waiting rows={5} words label="Reading the job" />}
      </div>
    </article>
  );
}
