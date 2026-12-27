import { EYE, HAWK_HEAD } from "./art";

/** The eye of the drawings: it goes behind the line, so the brow lies over it. */
function Eye({ className }: { className?: string }) {
  return (
    <g className={className}>
      <circle className="fill-eye" cx={EYE.x} cy={EYE.y} r={EYE.ball} />
      <circle className="pupil fill-pupil" cx={EYE.x - 14} cy={EYE.y} r={EYE.pupil} />
    </g>
  );
}

/** The head in one line, for 64px and up. */
export function Hawk({ className }: { className?: string }) {
  return (
    <svg viewBox="40 30 1140 1040" className={className} aria-hidden="true">
      <Eye />
      <path
        d={HAWK_HEAD}
        fill="none"
        className="stroke-thread"
        strokeWidth="16"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
