import type { ReactNode } from "react";
import type { Job } from "@/contract/schema";
import { whereWords } from "@/site/words";
import { CompanyLogo } from "@/ui/company-logo";
import { cx } from "@/ui/cx";
import { Checkbox } from "@/ui/field";
import { Fact } from "@/ui/signs";
import { ScoreBar, Scoring, Status } from "@/ui/status";
import { When } from "@/ui/when";

/**
 * Every row is as high as the next, so the line finds the boxes of those far down too. Only the words are left undrawn
 * until they come into view, not the box: it lies over the line, and the color of an open row under it.
 */
export function JobRow({
  job,
  open,
  picked,
  scoring,
  onOpen,
  onPick,
}: {
  job: Job;
  open: boolean;
  picked: boolean;
  /** Their AI is at it. */
  scoring: boolean;
  onOpen: (byKeyboard: boolean) => void;
  onPick: () => void;
}) {
  const applied = job.application;
  const { place, way } = whereWords(job);
  return (
    <li
      className={cx(
        "@container flex h-23 scroll-mt-16 scroll-mb-34 border-rule border-b lg:scroll-my-0",
        open ? "lg:bg-open" : "lg:hover:bg-hover",
      )}
    >
      {applied ? (
        <span className="w-14 shrink-0 max-[22.5rem]:w-11" />
      ) : (
        // biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control
        <label className="z-3 grid w-14 shrink-0 place-items-center max-[22.5rem]:w-11">
          <span className="flex" data-bead={picked ? job.listingId : undefined}>
            <Checkbox checked={picked} onChange={onPick} aria-label={`Pick ${job.title} at ${job.company}`} />
          </span>
        </label>
      )}
      <button
        type="button"
        data-job={job.listingId}
        aria-current={open || undefined}
        onClick={(event) => onOpen(event.detail === 0)}
        className="-ml-2 -outline-offset-2 flex min-w-0 flex-1 items-center gap-3.5 pr-4 pl-2 text-left [content-visibility:auto] max-[22.5rem]:gap-3 lg:pr-5"
      >
        <CompanyLogo company={job.company} logo={job.logo} />
        <span className="grid min-w-0 flex-1 grid-cols-1 gap-0.5 text-sm">
          <Line end={job.postedAt && <When at={job.postedAt} className="nums text-muted" />}>
            <span dir="auto" className="truncate text-[1.0625rem]">
              {job.title}
            </span>
          </Line>
          {/* The company gives way to the pay, but some of its name always stays. */}
          <span className="flex min-h-5.5 min-w-0 items-center justify-between gap-4">
            <span dir="auto" className="min-w-16 shrink-99 truncate">
              {job.company}
            </span>
            {job.salary && <span className="nums max-w-[68%] truncate text-muted">{shortPay(job.salary)}</span>}
          </span>
          <Line
            end={
              applied ? (
                <Status app={{ status: applied.status, review: true, confirmed: null }} />
              ) : job.score ? (
                <ScoreBar score={job.score} />
              ) : (
                scoring && <Scoring />
              )
            }
          >
            <span className="flex min-w-0 gap-3.5 text-muted">
              {place && <Fact sign="place">{place}</Fact>}
              {way && (
                <Fact
                  sign={job.workplace ?? "place"}
                  className={place && cx("shrink-0", applied && "@max-[27rem]:sr-only")}
                >
                  {way}
                </Fact>
              )}
            </span>
          </Line>
        </span>
      </button>
    </li>
  );
}

const PERIODS = { " a year": "", " a month": "/mo", " a week": "/wk", " an hour": "/h" };
/** "€3,500 to €4,200/mo". Pay is a year's when nothing else is said. */
const shortPay = (pay: string) =>
  pay.replace(/ an? (?:year|month|week|hour)$/, (said) => PERIODS[said as keyof typeof PERIODS]);

/** What it is about at the start, and at the end what one compares from row to row. The start gives way. */
const Line = ({ children, end }: { children: ReactNode; end: ReactNode }) => (
  <span className="flex min-h-5.5 min-w-0 items-center justify-between gap-4">
    {children}
    {end && <span className="flex shrink-0 items-center">{end}</span>}
  </span>
);
