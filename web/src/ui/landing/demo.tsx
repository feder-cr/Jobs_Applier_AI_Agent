"use client";

import { useEffect, useRef, useState } from "react";
import { Button } from "../button";
import { cx } from "../cx";
import { Radio } from "../field";
import { tellHawk } from "../mascot";
import { Mark } from "../status";

const ANSWERS = ["None", "1 month", "3 months"];
const KNOWN = [
  ["Full name", "Ada Rossi"],
  ["Resume", "Ada-Rossi.pdf"],
];

/** A small form to answer and send, with the one thing a resume does not say. Nothing here leaves the page. */
export function Demo({ className }: { className?: string }) {
  const [answer, setAnswer] = useState<string | null>(null);
  const [stage, setStage] = useState<"reading" | "sending" | "sent">("reading");
  const first = useRef<HTMLFieldSetElement>(null);
  useEffect(() => {
    if (stage !== "sending") return;
    const timer = setTimeout(() => {
      setStage("sent");
      tellHawk("sent");
    }, 1400);
    return () => clearTimeout(timer);
  }, [stage]);

  // One button all the way through, and never really disabled, so that whoever pressed it by keyboard is still on it.
  const press = () => {
    if (stage === "sending") return;
    if (stage === "sent") {
      setAnswer(null);
      setStage("reading");
    } else if (answer) {
      setStage("sending");
      tellHawk("working");
    } else {
      first.current?.querySelector("input")?.focus();
      tellHawk("waiting");
    }
  };

  return (
    <section aria-label="Try the review" className={className}>
      <div className="flex flex-wrap items-baseline gap-x-3">
        <h2 className="display text-d4">Backend Engineer</h2>
        <p className="text-muted">Northwind, Berlin</p>
      </div>
      <dl className="mt-4 flex gap-x-10">
        {KNOWN.map(([name, value]) => (
          <div key={name}>
            <dt className="text-muted text-sm leading-snug">{name}</dt>
            <dd className="leading-snug">{value}</dd>
          </div>
        ))}
      </dl>
      <fieldset
        ref={first}
        disabled={stage !== "reading"}
        className={cx(
          "mt-5 rounded border px-4 pt-3.5 pb-2 transition-colors",
          answer ? "border-rule" : "wait border-transparent",
        )}
      >
        <legend className="sr-only">What is your notice period?</legend>
        <p aria-hidden="true" className="flex items-center gap-2">
          <Mark tone={answer ? "done" : "waiting"} />
          What is your notice period?
        </p>
        <div className="flex flex-wrap gap-x-5">
          {ANSWERS.map((one) => (
            // biome-ignore lint/a11y/noLabelWithoutControl: the dot inside is the control
            <label key={one} className="flex min-h-11 items-center gap-2">
              <Radio name="demo-notice" checked={answer === one} onChange={() => setAnswer(one)} />
              {one}
            </label>
          ))}
        </div>
      </fieldset>
      <div className="mt-5 flex min-h-11 items-center justify-between gap-2">
        <p aria-live="polite" className="flex items-center gap-2">
          {stage === "reading" && (answer ? "All answered" : <span className="text-wait">1 answer needed</span>)}
          {stage === "sending" && (
            <>
              <Mark tone="working" /> Sending
            </>
          )}
          {stage === "sent" && (
            <span className="flex items-center gap-2 text-good">
              <Mark tone="done" winged className="size-[1.8em]" /> Sent and confirmed
            </span>
          )}
        </p>
        <Button
          look={answer && stage === "reading" ? "main" : "plain"}
          onClick={press}
          aria-disabled={stage === "sending"}
        >
          {stage === "reading" ? "Send application" : "Start over"}
        </Button>
      </div>
      <p className="mt-5 text-balance text-muted text-sm leading-snug">
        Try it. The jobs, the companies and Ada are invented, and nothing leaves this page.
      </p>
    </section>
  );
}
