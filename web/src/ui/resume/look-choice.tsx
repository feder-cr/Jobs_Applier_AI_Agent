import type { ReactNode } from "react";
import type { ResumeLook } from "@/contract/schema";
import { cx } from "../cx";
import { TemplatePicture } from "../template-picture";

export const TEMPLATES: { template: ResumeLook["template"]; name: string; suits: string }[] = [
  { template: "classic", name: "Classic", suits: "Law, finance, public service, and when unsure" },
  { template: "modern", name: "Modern", suits: "Product, design and technical work" },
  { template: "compact", name: "Compact", suits: "Long careers. Skills come first" },
  { template: "timeline", name: "Timeline", suits: "Germany, Austria and Switzerland. Dates on the left" },
];

interface Choice {
  look: ResumeLook;
  onLook: (look: ResumeLook) => void;
}

/**
 * The templates as small pages in a row over the big one. Whom one suits stands behind them, or, where the paper is right
 * under them, shows over it while the person is choosing.
 */
export function TemplateChoice({ look, onLook }: Choice) {
  const chosen = TEMPLATES.find((one) => one.template === look.template);
  return (
    <fieldset className="min-w-0">
      <legend className="sr-only">Template</legend>
      <div className="-ml-1.5 flex flex-wrap items-center gap-x-1 gap-y-2 lg:max-xl:ml-0">
        {TEMPLATES.map(({ template, name, suits }, at) => (
          <label
            key={template}
            className="group relative flex items-center gap-2.5 rounded p-1.5 pr-3 text-muted hover:text-ink has-checked:text-ink has-focus-visible:outline-2 has-focus-visible:outline-wait max-sm:flex-col max-sm:gap-1 max-sm:p-1.5 lg:max-xl:flex-col lg:max-xl:gap-1 lg:max-xl:px-0.5"
          >
            <input
              type="radio"
              name="template"
              value={template}
              checked={look.template === template}
              onChange={() => onLook({ ...look, template })}
              className="peer sr-only"
            />
            <TemplatePicture template={template} className="h-10 w-auto rounded-sm border border-rule" />
            {/* The chosen one is black and has a thin line under it, as the tabs have. */}
            <span className="border-transparent border-b pb-0.5 leading-tight group-has-checked:border-ink max-sm:text-sm lg:max-xl:text-sm">
              {name}
            </span>
            <span className="sr-only">. {suits}</span>
            <span
              aria-hidden="true"
              className={cx(
                "absolute top-full z-10 mt-1 hidden w-max max-w-sm rounded bg-ink px-3 py-1.5 text-ground text-sm leading-snug group-hover:z-20 lg:max-xl:max-w-60 lg:group-has-focus-visible:block lg:group-hover:block",
                at < 3 ? "left-0" : "right-0",
              )}
            >
              {suits}.
            </span>
          </label>
        ))}
        <p className="pl-1.5 text-muted text-sm leading-snug max-sm:w-full lg:hidden" aria-hidden="true">
          {chosen?.suits}.
        </p>
      </div>
    </fieldset>
  );
}

/** The paper and the language of the headings, as two words that can be changed in the line that names them. */
export function PaperChoice({ look, onLook }: Choice) {
  return (
    <>
      <Word
        name="Paper"
        value={look.paper}
        onChange={(paper) => onLook({ ...look, paper: paper as ResumeLook["paper"] })}
      >
        <option value="letter">US Letter</option>
        <option value="a4">A4</option>
      </Word>
      <Word
        label={
          <span>
            <span className="max-sm:sr-only lg:max-2xl:sr-only">Headings </span>
            <span className="lg:max-xl:sr-only">in</span>
          </span>
        }
        value={look.language}
        onChange={(language) => onLook({ ...look, language: language as ResumeLook["language"] })}
      >
        <option value="en">English</option>
        <option value="de">German</option>
      </Word>
    </>
  );
}

function Word({
  label,
  name,
  value,
  onChange,
  children,
}: {
  label?: ReactNode;
  /** What it is called where the word speaks for itself. */
  name?: string;
  value: string;
  onChange: (value: string) => void;
  children: ReactNode;
}) {
  return (
    <label className="inline-flex min-h-11 items-center gap-1.5">
      {label}
      <span className="relative">
        <select
          aria-label={name}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          className="field-sizing-content link appearance-none rounded-sm bg-transparent pr-5 pointer-coarse:min-h-11"
        >
          {children}
        </select>
        <svg
          viewBox="0 0 12 12"
          className="pointer-events-none absolute top-1/2 right-0.5 size-3 -translate-y-1/2"
          aria-hidden="true"
        >
          <path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
      </span>
    </label>
  );
}
