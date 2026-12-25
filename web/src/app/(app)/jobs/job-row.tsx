import type { Job } from "@/contract/schema";
import { placeWords } from "@/site/words";
import { cx } from "@/ui/cx";
import { Checkbox } from "@/ui/field";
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
  return (
    <li
      className={cx(
        "flex h-16 scroll-mt-16 scroll-mb-34 border-rule border-b lg:scroll-my-0",
        open ? "lg:bg-open" : "lg:hover:bg-hover",
      )}
    >
      {applied ? (
        <span className="w-14 shrink-0 lg:w-15" />
      ) : (
        // biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control
        <label className="z-3 grid w-14 shrink-0 place-items-center pr-1 lg:w-15 lg:pr-0">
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
        className="-ml-2 -outline-offset-2 grid min-w-0 flex-1 grid-cols-1 content-center pr-4 pl-2 text-left [content-visibility:auto] lg:pr-5"
      >
        <span className="flex items-center justify-between gap-4">
          <span className="truncate text-[1.0625rem]">{job.title}</span>
          <span className="flex shrink-0 items-center gap-2 text-muted text-sm">
            {job.score ? <ScoreBar score={job.score} /> : scoring && <Scoring />}
            {job.postedAt && <When at={job.postedAt} className="nums min-w-9.5 text-right" />}
          </span>
        </span>
        <span className="flex items-center justify-between gap-4 text-muted">
          <span className="truncate">
            <b className="text-ink">{job.company}</b>
            <span className="ml-2">{placeWords(job)}</span>
          </span>
          {applied ? (
            <Status app={{ status: applied.status, review: true, confirmed: null }} />
          ) : (
            job.salary && <span className="nums shrink-0">{job.salary.replace(" a year", "")}</span>
          )}
        </span>
      </button>
    </li>
  );
}
