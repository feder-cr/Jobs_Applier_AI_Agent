import type { Application, Score } from "@/contract/schema";
import { statusWords, type Tone } from "@/site/words";
import { cx } from "./cx";

const COLOR: Record<Tone, string> = {
  working: "text-muted",
  waiting: "text-wait",
  done: "text-good",
  unsure: "text-muted",
  failed: "text-bad",
  never: "text-muted",
};
const TICK = "M4 13.5L9.5 19C12 13 16 8 20.5 5";

/** Each state is a drawing of its own, so it is never told by color alone. The hawk's eye is what waits for the person. */
export function Mark({
  tone,
  winged,
  className,
}: {
  tone: Tone;
  /** The company said it has it: the tick grows a wing. */
  winged?: boolean;
  className?: string;
}) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={cx("[:where(&)]:size-[1.4em] shrink-0", COLOR[tone], tone === "working" && "round", className)}
      aria-hidden="true"
    >
      {tone === "working" && <path pathLength="1" d="M12 3.6A8.4 8.4 0 1 1 3.6 12" />}
      {tone === "waiting" && (
        <>
          <circle cx="12" cy="13.4" r="6.6" className="fill-eye" stroke="none" />
          <circle cx="11" cy="13.4" r="3.3" className="fill-pupil" stroke="none" />
          <path d="M3 10.6C8.4 9.6 13.6 5.6 21 5" className="stroke-ink" strokeWidth="1.3" />
        </>
      )}
      {tone === "done" && !winged && <path d={TICK} />}
      {tone === "done" && winged && (
        <path d="M1.8 12L7 18.6C9.6 11 14.6 5.4 22 3C21.4 7 18.8 9.3 15.4 10.2C18 10.4 19 10.8 19.8 11.4C17.6 14.6 14.6 15.6 11.4 15.6" />
      )}
      {tone === "unsure" && <path strokeDasharray="1.7 3.1" d={TICK} />}
      {(tone === "failed" || tone === "never") && <path d="M6 6L18 18M18 6L6 18" />}
    </svg>
  );
}

export function Status({
  app,
  className,
}: {
  app: Pick<Application, "status" | "review" | "confirmed">;
  className?: string;
}) {
  const { words, tone } = statusWords(app);
  return (
    <span className={cx("inline-flex items-center gap-2 whitespace-nowrap", COLOR[tone], className)}>
      <Mark tone={tone} winged={Boolean(app.confirmed)} />
      {words}
    </span>
  );
}

const STROKES = [3, 11.6, 20.2, 28.8, 37.4];

/** How well the job fits, as their own AI judged it: one stroke of a claw for each point of five. */
export function ScoreBar({ score, className }: { score: Score; className?: string }) {
  return (
    <svg
      viewBox="0 0 44 18"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      className={cx("h-4.5 w-11 shrink-0 text-ink", className)}
      role="img"
      aria-label={`Fits ${score.value} of 5`}
    >
      {score.reason && <title>{score.reason}</title>}
      {STROKES.map((x, step) =>
        step < score.value ? (
          <path key={x} d={`M${x} 15.5l3.4 -13`} />
        ) : (
          <path key={x} d={`M${x} 15.5l.4 -1.5`} opacity="0.4" />
        ),
      )}
    </svg>
  );
}

/** Where the strokes will be, while their AI judges the job. */
export function Scoring() {
  return (
    <svg
      viewBox="0 0 44 18"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      className="working h-4.5 w-11 shrink-0 text-muted"
      role="img"
      aria-label="Being scored"
    >
      {STROKES.map((x) => (
        <path key={x} d={`M${x} 15.5l.4 -1.5`} />
      ))}
    </svg>
  );
}
