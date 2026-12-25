"use client";

import { type FocusEvent, type KeyboardEvent, type ReactNode, useId, useRef, useState } from "react";
import type { ReviewField } from "@/contract/schema";
import {
  controlFor,
  type Edits,
  inWords,
  isOpen,
  isResume,
  safeLinks,
  sectionsOf,
  type Value,
  valueIn,
} from "@/site/review-form";
import { Button } from "../button";
import { cx } from "../cx";
import { Tick } from "../field";
import { AnswerControl } from "./answer";
import { ASK, Ask } from "./ask";
import { inOrder, isLong } from "./order";

export interface SheetProps {
  fields: ReviewField[];
  edits: Edits;
  /** What the company's form did not take, by field. */
  problems?: ReadonlyMap<string, string>;
  /** Everything it did not take since the page was opened. It stays among the questions once it is put right. */
  returned?: ReadonlySet<string>;
  /** The form can no longer be sent. It is shown to be read, and nothing in it waits. */
  closed?: boolean;
  /** Null takes the person's change back. */
  onEdit: (field: ReviewField, value: Value) => void;
  onUndo: (field: ReviewField) => void;
  resumeHref?: string;
  /** Help with the open questions, under them. */
  help?: ReactNode;
}

/** The place of a field on the page, for jumping to it. */
export const rowId = (fieldId: string) => `field-${encodeURIComponent(fieldId)}`;

const NONE: ReadonlySet<string> = new Set();
const isTyped = (target: Element) =>
  target instanceof HTMLTextAreaElement ||
  (target instanceof HTMLInputElement && !["radio", "checkbox"].includes(target.type));
/** A link or a small button, 44px to a finger and not to the eye. */
const TAP = "link relative z-1 pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5";

/** The row the person is in, and whether it was open when they came to it. */
interface Hand {
  fieldId: string;
  open: boolean;
}

/**
 * The company's form as it will be sent: first what waits for the person, each with the eye before it, then what is
 * filled in, a line for each. Every answer that may be changed is changed where it stands.
 */
export function Sheet({
  fields,
  edits,
  problems,
  returned = NONE,
  closed = false,
  onEdit,
  onUndo,
  resumeHref,
  help,
}: SheetProps) {
  // While someone types in a row it keeps its eye, which would go with the first letter.
  const [hand, setHand] = useState<Hand | null>(null);
  const pressing = useRef(false);
  /** Leaving a row changes how high it is. Halfway a press that would move another row from under it, and lose it. */
  const leave = (fieldId: string) => {
    const go = () => setHand((had) => (had?.fieldId === fieldId ? null : had));
    if (pressing.current) window.addEventListener("mouseup", () => setTimeout(go), { once: true });
    else go();
  };
  const { asks, rest } = inOrder(fields, returned);
  const isWaiting = (field: ReviewField) => {
    if (closed) return false;
    return hand?.fieldId === field.fieldId ? hand.open : isOpen(field, edits) || !!problems?.has(field.fieldId);
  };
  const row = (field: ReviewField, asks: boolean) => (
    <Row
      key={field.fieldId}
      field={field}
      edits={edits}
      problem={problems?.get(field.fieldId)}
      asks={asks}
      waiting={isWaiting(field)}
      closed={closed}
      inHand={hand?.fieldId === field.fieldId}
      onHand={(on) => (on ? setHand({ fieldId: field.fieldId, open: isWaiting(field) }) : leave(field.fieldId))}
      onEdit={(value) => onEdit(field, value)}
      onUndo={() => onUndo(field)}
      resumeHref={resumeHref}
    />
  );
  return (
    <article
      className="@container border-rule border-t"
      onMouseDownCapture={() => {
        pressing.current = true;
        window.addEventListener(
          "mouseup",
          () => {
            pressing.current = false;
          },
          { once: true },
        );
      }}
    >
      {asks.length > 0 && (
        <section aria-label="Your answers">
          {asks.map((field) => row(field, true))}
          {help}
        </section>
      )}
      {rest.length > 0 && (
        <section className="px-4 pt-6 pb-8 md:px-10">
          <h3 className="display text-d5">
            {closed
              ? "What was filled in"
              : `${asks.length > 0 ? "The rest" : "Everything"} is filled in. Read it through.`}
          </h3>
          {sectionsOf(rest).map((section) => (
            <div key={section.fields[0]?.fieldId} className="mt-4">
              {section.name && <h4 className="border-rule border-b pb-1.5">{section.name}</h4>}
              {section.fields.map((field) => row(field, false))}
            </div>
          ))}
        </section>
      )}
    </article>
  );
}

function Row({
  field,
  edits,
  problem,
  asks,
  waiting,
  closed,
  inHand,
  onHand,
  onEdit,
  onUndo,
  resumeHref,
}: {
  field: ReviewField;
  edits: Edits;
  problem?: string;
  /** Among the questions on top, with its control always out. */
  asks: boolean;
  waiting: boolean;
  closed: boolean;
  inHand: boolean;
  onHand: (on: boolean) => void;
  onEdit: (value: Value) => void;
  onUndo: () => void;
  resumeHref?: string;
}) {
  const id = useId();
  const row = useRef<HTMLFieldSetElement>(null);
  const before = useRef<Value>(null);
  const control = controlFor(field);
  const value = valueIn(field, edits);
  const changed = edits.has(field.fieldId);
  const draft = field.draft;
  const words = inWords(field, value);
  const links = safeLinks(field.links);
  const big = asks || waiting;
  const writing = !asks && inHand;

  const focus = (what: string) =>
    requestAnimationFrame(() => row.current?.querySelector<HTMLElement>(what)?.focus({ preventScroll: true }));
  const start = () => {
    before.current = value;
    onHand(true);
    focus("input, select, textarea");
  };
  const stop = () => {
    onHand(false);
    focus("button, input, select, textarea");
  };

  let answer: ReactNode = null;
  if (control === "reading") {
    answer = <p className="max-w-[68ch] whitespace-pre-line">{words}</p>;
  } else if (control === "file") {
    answer = (
      <p className="flex flex-wrap items-baseline gap-x-5 gap-y-1">
        <span className={cx("[overflow-wrap:anywhere]", changed && "text-muted line-through")}>
          {field.fileName ?? "A file"}
        </span>
        {resumeHref && isResume(field) && (
          <a href={resumeHref} target="_blank" rel="noopener" className={TAP}>
            Open
          </a>
        )}
        {field.removable && (
          <button type="button" onClick={() => (changed ? onUndo() : onEdit(null))} className={TAP}>
            {changed ? "Put it back" : "Leave it out"}
          </button>
        )}
      </p>
    );
  } else if (control !== "tick" && (big || writing) && field.editable) {
    answer = (
      <AnswerControl
        field={field}
        value={value}
        onChange={onEdit}
        labelId={`${id}-label`}
        describedBy={problem ? `${id}-problem` : undefined}
        invalid={problem !== undefined}
      />
    );
  } else if (control !== "tick" && field.editable) {
    // The press may land anywhere on the line, so what it covers is larger than what is written.
    answer = (
      <button
        type="button"
        onClick={start}
        aria-describedby={`${id}-label`}
        className="group flex w-full items-baseline justify-between gap-4 text-left after:absolute after:inset-0"
      >
        <span className="min-w-0 max-w-[68ch] whitespace-pre-line [overflow-wrap:anywhere]">
          {words || <span className="text-muted">Left empty</span>}
        </span>
        <span className="shrink-0 text-muted underline-offset-4 group-hover:text-ink group-hover:underline">Edit</span>
      </button>
    );
  } else if (control !== "tick") {
    answer = <p className="[overflow-wrap:anywhere]">{words || <span className="text-muted">Left empty</span>}</p>;
  }

  const label = (
    <>
      {waiting && <span className="sr-only">Open: </span>}
      {field.label}
      {!field.required && field.editable && <span className="text-muted"> (optional)</span>}
    </>
  );
  const tick = control === "tick" && (
    <Tick checked={value === true} disabled={!field.editable} onChange={(event) => onEdit(event.target.checked)}>
      {label}
    </Tick>
  );
  /** Of what was there first: it would jump while it is written. */
  const under = control === "text" || control === "reading" || isLong(inWords(field, field.value));
  return (
    <fieldset
      ref={row}
      aria-labelledby={`${id}-label`}
      id={rowId(field.fieldId)}
      data-open={waiting || undefined}
      // A press on a word in the row keeps the focus in it. Without this it would leave, and put the control away.
      tabIndex={-1}
      onFocus={(event: FocusEvent) => {
        // Among the lines the control goes once the line is right, so there every kind stays until they leave.
        if (big && !inHand && (!asks || isTyped(event.target))) onHand(true);
      }}
      onBlur={(event) => {
        // What was typed is kept already. Leaving the row only puts the control away.
        if (inHand && !row.current?.contains(event.relatedTarget)) onHand(false);
      }}
      onKeyDown={(event: KeyboardEvent) => {
        // With ctrl it is the key that sends, which is the page's.
        if (!writing || big || event.ctrlKey || event.metaKey) return;
        const oneLine = !(event.target instanceof HTMLTextAreaElement);
        if (event.key === "Escape") onEdit(before.current);
        if (event.key === "Escape" || (event.key === "Enter" && oneLine)) {
          event.preventDefault();
          stop();
        }
      }}
      className={cx(
        big ? ASK : "relative min-w-0 border-rule border-b py-1.5 pointer-coarse:py-2.5",
        asks && "border-b",
        // From one edge of the page to the other, also among the lines.
        waiting && !asks && "-mx-4 border-b md:-mx-10",
        !big && !under && "@xl:grid @xl:grid-cols-[min(17rem,40%)_minmax(0,1fr)] @xl:items-baseline @xl:gap-x-6",
      )}
    >
      {big ? (
        <Ask
          id={`${id}-label`}
          sign={closed ? undefined : waiting ? "waiting" : "done"}
          long={field.label.length > 90 || control === "tick"}
        >
          {control === "tick" ? tick : label}
        </Ask>
      ) : (
        <div id={`${id}-label`} className={cx("leading-snug", control === "tick" ? "col-span-full" : "text-muted")}>
          {control === "tick" ? tick : label}
        </div>
      )}
      <div
        className={cx("min-w-0", big ? control !== "tick" && "mt-3" : writing && (under ? "mt-1.5" : "@max-xl:mt-1.5"))}
      >
        {answer}
        {problem && (
          <p id={`${id}-problem`} className="mt-2 text-bad">
            {problem}
          </p>
        )}
        {waiting && field.needsAnswer && inWords(field, field.value) && !changed && (
          <p className="mt-2">There is a blank left to fill in.</p>
        )}
        {changed && control !== "file" && !waiting && (
          <p className={cx("relative z-1 flex w-fit gap-3 text-sm", big || writing ? "mt-2.5" : "mt-1")}>
            <span className="text-muted">
              {draft && JSON.stringify(value) === JSON.stringify(draft.value)
                ? "Suggested by your AI, kept by you"
                : "Your answer"}
            </span>
            <button
              type="button"
              onClick={() => {
                onUndo();
                focus("button, input, select, textarea");
              }}
              className={TAP}
            >
              Undo
            </button>
          </p>
        )}
        {draft && !changed && (
          <div className="mt-4">
            <p className="text-muted text-sm">Your AI suggests</p>
            <p className="mt-1 max-w-[62ch] whitespace-pre-line text-[1.0625rem]">
              {inWords({ ...field, shown: null }, draft.value)}
            </p>
            <p className="mt-1.5 text-muted text-sm">Based on: {draft.basis}</p>
            <Button
              className="mt-3"
              onClick={() => {
                onEdit(draft.value);
                focus("input, select, textarea");
              }}
            >
              Use this answer
            </Button>
          </div>
        )}
        {links.length > 0 && (
          <ul className="relative z-1 mt-1.5 grid gap-1">
            {links.map(({ label: name, url }) => (
              <li key={url}>
                <a href={url} target="_blank" rel="noopener noreferrer" className={TAP}>
                  {name || url}
                </a>{" "}
                <span className="text-muted text-sm">{new URL(url).host}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </fieldset>
  );
}
