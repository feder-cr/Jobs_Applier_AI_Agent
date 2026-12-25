"use client";

import { type ReactNode, useState } from "react";
import type { ResumeChange, ResumeDocument } from "@/contract/schema";
import { changeKey, wordChanges } from "@/resume/changes";
import { kindOf, placeWords, valueAt } from "@/site/resume-form";
import { Button } from "../button";
import { cx } from "../cx";
import { Checkbox, TextArea } from "../field";

/** Marks a change for the keys that go from one to the next. */
export const CHANGE = "data-change";

/** What is different from the person's own resume, word by word. Each change is taken or left. */
export function Changes({
  changes,
  base,
  proposal,
  dropped,
  onTake,
  onWords,
}: {
  changes: ResumeChange[];
  /** The person's own resume, which the paths of what was left out lead into. */
  base: ResumeDocument;
  proposal: ResumeDocument;
  dropped: ReadonlySet<string>;
  onTake: (key: string, take: boolean) => void;
  /** Other words for a line, from the person. */
  onWords: (path: string, text: string) => void;
}) {
  return (
    <ol className="[overflow-wrap:anywhere]">
      {changes.map((change) => {
        const key = changeKey(change);
        const isText = typeof valueAt(proposal, change.path) === "string" && change.after !== null;
        return (
          <Change
            key={key}
            change={change}
            place={placeWords(change.after === null ? base : proposal, change.path)}
            taken={!dropped.has(key)}
            onTake={(take) => onTake(key, take)}
            onWords={isText ? (text) => onWords(change.path, text) : undefined}
          />
        );
      })}
    </ol>
  );
}

const KIND = { words: "", new: "New", "left out": "Left out", order: "Another order" };

function Change({
  change,
  place,
  taken,
  onTake,
  onWords,
}: {
  change: ResumeChange;
  place: string;
  taken: boolean;
  onTake: (take: boolean) => void;
  onWords?: (text: string) => void;
}) {
  const [writing, setWriting] = useState<string | null>(null);
  const kind = kindOf(change);
  return (
    <li className="border-rule border-t pt-2.5 pb-4 has-[[data-change]:focus-visible]:bg-hover">
      {/* biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control */}
      <label className="flex items-start gap-4 py-2 pointer-coarse:py-2.5">
        <span className="min-w-0 flex-1">
          <b>{place}</b>
          {KIND[kind] && <span className="block text-muted">{KIND[kind]}</span>}
        </span>
        <span className={cx("shrink-0", !taken && "text-muted")}>{taken ? "Taken" : "Stays as it was"}</span>
        <span className="flex">
          <Checkbox checked={taken} onChange={(event) => onTake(event.target.checked)} {...{ [CHANGE]: "" }} />
        </span>
      </label>
      {writing === null ? (
        <Words change={change} taken={taken} />
      ) : (
        <TextArea
          aria-label={`Other words for ${place}`}
          autoFocus
          maxLength={2000}
          className="mt-1 resize-none"
          value={writing}
          onChange={(event) => setWriting(event.target.value)}
        />
      )}
      {onWords &&
        taken &&
        (writing === null ? (
          <Button look="quiet" className="-ml-1.5 mt-1.5" onClick={() => setWriting(change.after ?? "")}>
            Change the words
          </Button>
        ) : (
          <div className="mt-3 flex gap-3">
            <Button
              disabled={!writing.trim()}
              onClick={() => {
                onWords(writing.replace(/\s+/g, " ").trim());
                setWriting(null);
              }}
            >
              Keep these words
            </Button>
            <Button look="quiet" onClick={() => setWriting(null)}>
              Cancel
            </Button>
          </div>
        ))}
    </li>
  );
}

/** A line of a resume is read word by word, so it is large and not loud. A longer one is a little smaller. */
const sizeOf = (text: string) => (text.length <= 160 ? "text-xl leading-snug" : "text-lg leading-normal");

/** Both ways the line can go: what the resume will say is large, and what it will not say is small and struck out. */
function Words({ change, taken }: { change: ResumeChange; taken: boolean }) {
  const { before, after } = change;
  const kind = kindOf(change);
  if (kind === "order") return <Order before={before ?? ""} after={after ?? ""} taken={taken} />;
  if (kind === "left out") return <Line text={before ?? ""} says="before" on={!taken} />;
  if (kind === "new") return <Line text={after ?? ""} says="now" on={taken} />;
  const pieces = wordChanges(change);
  const kept = pieces.filter((piece) => piece.kind === "same").reduce((sum, { text }) => sum + text.length, 0);
  // With little in common, marking each new word would mark them all.
  const isOther = kept < (after?.length ?? 0) / 3;
  return (
    <>
      <Line text={before ?? ""} says="before" on={!taken} />
      <Line text={after ?? ""} says="now" on={taken}>
        {!isOther &&
          pieces.map(({ kind: of, text }, at) => {
            if (of === "removed") return null;
            const words = text.trimEnd();
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: pieces of one text, in order
              <span key={at}>
                {of === "added" && taken ? <New>{words}</New> : words}
                {text.slice(words.length) || " "}
              </span>
            );
          })}
      </Line>
    </>
  );
}

function Line({
  text,
  says,
  on,
  children,
}: {
  text: string;
  says: "before" | "now";
  /** It is what the resume will say. */
  on: boolean;
  children?: ReactNode;
}) {
  const Tag = on ? "p" : "del";
  return (
    <Tag
      className={cx("mt-2 block text-pretty", on ? sizeOf(text) : "text-muted leading-snug line-through decoration-1")}
    >
      <span className="sr-only">{says}: </span>
      {children || text}
    </Tag>
  );
}

/** A thin brown line under the words. */
const New = ({ children }: { children: string }) => (
  <ins className="underline decoration-1 decoration-wait underline-offset-4">{children}</ins>
);

/** The lines in the order they will have, and where each of them stood. */
function Order({ before, after, taken }: { before: string; after: string; taken: boolean }) {
  const old = before.split("\n");
  const lines = taken ? after.split("\n") : old;
  return (
    <ol className="mt-2 grid gap-2 text-lg leading-snug">
      {lines.map((line, at) => {
        const was = old.indexOf(line);
        return (
          <li key={line} className="flex gap-3">
            <b className="nums w-4 shrink-0">{at + 1}</b>
            <span className="min-w-0 flex-1">{line}</span>
            {was >= 0 && was !== at && <span className="nums shrink-0 text-base text-muted">was {was + 1}</span>}
          </li>
        );
      })}
    </ol>
  );
}
