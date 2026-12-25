import { cx } from "../cx";
import { Mark, ScoreBar } from "../status";
import { LandingPart, THREE } from "./part";

const FOUND = [
  {
    title: "Backend Engineer",
    at: "Northwind, Berlin",
    why: "Your years with Python and PostgreSQL are close to what this team describes.",
    fit: 5,
    picked: true,
  },
  {
    title: "Go Engineer",
    at: "Kestrel, Berlin",
    why: "Warehouse software, close to your work at Marlin Freight.",
    fit: 4,
    picked: true,
  },
  {
    title: "Backend Engineer, Search",
    at: "Larkfield, remote",
    why: "Asks for search experience your resume does not show.",
    fit: 3,
    picked: false,
  },
];

const LINES = [
  { asks: "Latest job", says: "Backend Engineer at Marlin Freight, March 2023 to today", from: "From your resume" },
  { asks: "When could you start?", says: "February 1, 2027", from: "Asked of you" },
  {
    asks: "What have you built that lasted?",
    says: "The booking system at Marlin Freight, through three peak seasons.",
    from: "Proposed by your AI, kept by you",
  },
];

const OUTCOMES = [
  {
    tone: "done",
    words: "Sent and confirmed",
    more: "The company’s site said it has it. What was sent stays here to read.",
  },
  {
    tone: "waiting",
    words: "Ready to review",
    more: "It waits a week for you, then it is closed and not sent.",
  },
  {
    tone: "failed",
    words: "Not sent, not charged",
    more: "The company closed this job before the application was sent.",
  },
  {
    tone: "unsure",
    words: "May have arrived",
    more: "Their site stopped answering at the last step. AIHawk says so, and does not send it twice.",
  },
] as const;

const ROW = "border-rule border-t py-4 leading-snug first:border-t-0 first:pt-0 last:pb-0";

/** The three steps, each told by a piece of the app. All invented. */
export function How() {
  return (
    <>
      <LandingPart
        id="how"
        title="Say what you want. Pick what fits."
        text="Titles, places, how fresh. Your own AI can score each job against your resume and say why."
      >
        <ul>
          {FOUND.map(({ title, at, why, fit, picked }) => (
            <li key={title} className={cx(ROW, THREE, "flex items-center justify-between gap-4")}>
              <div className="flex min-w-0 items-center gap-3">
                <Picked yes={picked} />
                <div className="min-w-0">
                  <h3>{title}</h3>
                  <p className="text-muted text-sm">{at}</p>
                </div>
              </div>
              <div className="col-span-2 flex items-center justify-between gap-6">
                <p className="max-w-[44ch] text-pretty text-muted text-sm @max-xl:hidden">{why}</p>
                <ScoreBar score={{ value: fit, reason: "" }} />
              </div>
            </li>
          ))}
        </ul>
      </LandingPart>
      <LandingPart
        title="See the form before the company does."
        text="AIHawk fills in what your resume and details say. What they do not say, it asks you. Every line is yours to change."
      >
        <dl>
          {LINES.map(({ asks, says, from }) => (
            <div key={asks} className={cx(ROW, THREE, "@xl:items-end")}>
              <div className="col-span-2">
                <dt className="text-muted text-sm">{asks}</dt>
                <dd className="mt-0.5">{says}</dd>
              </div>
              <dd className="text-muted text-sm @max-xl:mt-1">{from}</dd>
            </div>
          ))}
        </dl>
      </LandingPart>
      <LandingPart
        title="You say yes. It arrives, or it costs nothing."
        text="Each application tells you what became of it, in words."
      >
        <ul>
          {OUTCOMES.map(({ tone, words, more }) => (
            <li key={words} className={cx(ROW, THREE, "items-center")}>
              <div className="flex items-center gap-3">
                <Mark tone={tone} winged className="size-6" />
                <h3>{words}</h3>
              </div>
              <p className="col-span-2 max-w-[56ch] text-pretty text-muted text-sm @max-xl:mt-0.5 @max-xl:pl-9">
                {more}
              </p>
            </li>
          ))}
        </ul>
      </LandingPart>
    </>
  );
}

/** The box beside a job in the list, which is not one to press here. */
const Picked = ({ yes }: { yes: boolean }) => (
  <svg viewBox="0 0 24 24" className="m-0.5 size-5 shrink-0" role="img" aria-label={yes ? "Picked" : "Not picked"}>
    <rect
      x="1"
      y="1"
      width="22"
      height="22"
      rx="3"
      strokeWidth="1.2"
      className={cx(yes ? "fill-go stroke-go" : "fill-field stroke-edge")}
    />
    {yes && (
      <path
        d="M6.5 12.6l3.7 3.7L17.5 8.6"
        fill="none"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="stroke-on-go"
      />
    )}
  </svg>
);
