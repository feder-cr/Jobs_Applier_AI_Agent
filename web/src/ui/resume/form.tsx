"use client";

import { type ClipboardEvent, type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { month } from "@/resume/document";
import { isoDate, STILL } from "@/resume/read/dates";
import type { Country } from "@/site/countries";
import {
  added,
  checked,
  type Editing,
  type Line,
  linkOf,
  MOST_IN_POINT,
  MOST_LINKS,
  MOST_POINTS,
  moved,
  pastedAt,
  removed,
  SECTIONS,
  type Section,
  skillsIn,
  valueAt,
  written,
} from "@/site/resume-form";
import { Button } from "../button";
import { cx } from "../cx";
import { Field, Select, TextArea, TextInput } from "../field";
import { Drawn, type Sign } from "../signs";
import { useSay } from "../toast";

interface Edit {
  editing: Editing;
  onEdit: (editing: Editing) => void;
}

/** Takes one thing out of a list, and offers to put it back. `words` name it. */
type OnRemove = (path: string, at: number, words: string) => void;

/** The place of a value on the page, for jumping to it: "at-work.0.position". */
const placeId = (path: string) => `at-${path}`;

/** Unfolds what a path is in. The page then scrolls to it with `goTo`. */
export const unfolded = (editing: Editing, path: string): Editing => {
  const [list, at] = path.split(".");
  const entry = `${list}.${at}`;
  return list === "basics" || editing.open.includes(entry) ? editing : { ...editing, open: [...editing.open, entry] };
};

export function goTo(path: string) {
  // A row of skills or links is one control for several paths.
  for (let at = path; at; at = at.slice(0, Math.max(0, at.lastIndexOf(".")))) {
    const place = document.getElementById(placeId(at));
    if (!place) continue;
    const { top, bottom } = place.getBoundingClientRect();
    if (top < 110 || bottom > window.innerHeight - 90) place.scrollIntoView({ block: "center" });
    const control = place.matches("input, textarea, select, button")
      ? place
      : place.querySelector("input, textarea, select, button");
    (control as HTMLElement | null)?.focus({ preventScroll: true });
    return;
  }
}

/** The whole resume, section by section. Entries are folded to a line until they are worked on. */
export function ResumeForm({ countries, ...props }: Edit & { countries: Country[] }) {
  const [undo, setUndo] = useState<{ words: string; before: Editing } | null>(null);
  const { editing, onEdit } = props;
  const edit = (now: Editing) => {
    setUndo(null);
    onEdit(now);
  };
  const remove: OnRemove = (path, at, words) => {
    onEdit(removed(editing, path, at));
    setUndo({ words, before: editing });
  };
  return (
    <div className={ON_PAPER}>
      <Part title="Contact">
        <Contact {...props} onEdit={edit} onRemove={remove} countries={countries} />
      </Part>
      <Part title="Summary">
        <div className="pt-3">
          <Value
            {...props}
            onEdit={edit}
            path="basics.summary"
            line={{ name: "summary", label: "Two or three sentences at the top", kind: "long", max: 2000 }}
          />
        </div>
      </Part>
      {SECTIONS.map((section) => (
        <Entries key={section.list} {...props} onEdit={edit} section={section} onRemove={remove} />
      ))}
      <div
        aria-live="polite"
        className="pointer-events-none fixed inset-x-4 bottom-[calc(4.75rem+max(0.25rem,env(safe-area-inset-bottom)))] z-40 flex justify-center lg:bottom-12 lg:justify-start"
      >
        {undo && (
          <p className="sheet rise pointer-events-auto flex min-w-0 max-w-md items-center gap-3 rounded-lg border border-ink py-1.5 pr-2 pl-4.5">
            <span className="min-w-0 truncate">{undo.words} removed.</span>
            <Button look="quiet" size="sm" className="shrink-0" onClick={() => edit(undo.before)}>
              Put it back
            </Button>
          </p>
        )}
      </div>
    </div>
  );
}

/** What is a guess has a brown line under it, and the word for it beside its name. */
const MARKER = "group/guess [&_:is(input,select,textarea)]:border-wait";

/** A part of the resume, under one thin rule. */
function Part({ title, add, children }: { title: string; add?: ReactNode; children?: ReactNode }) {
  return (
    <section className="border-rule border-t py-5">
      <header className="flex min-h-9 flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <h2 tabIndex={-1} className="display text-d4 outline-none">
          {title}
        </h2>
        {add}
      </header>
      {children}
    </section>
  );
}

const PAIR = "grid grid-cols-2 gap-x-5 gap-y-3.5 sm:gap-x-7";
const WHOLE = "max-sm:col-span-2";

/** Here a person writes on paper: on a line, without a box round it. */
const ON_PAPER =
  "[&_:is(input,select,textarea)]:rounded-none [&_:is(input,select,textarea)]:border-x-0 [&_:is(input,select,textarea)]:border-t-0 " +
  "[&_label]:mb-0 [&_:is(input,select,textarea)]:border-b [&_:is(input,select,textarea)]:bg-transparent [&_:is(input,select,textarea)]:pl-0 [&_:is(input,textarea)]:pr-0 " +
  "[&_textarea]:resize-none [&_:is(input,textarea):focus-visible]:outline-0 [&_:is(input,select,textarea):hover]:bg-hover [&_:is(input,select,textarea):focus-visible]:bg-hover " +
  "[&_:is(input,select,textarea):focus-visible]:shadow-[0_1px_0_var(--ink)]";

const CONTACT: Line[] = [
  { name: "name", label: "Name", required: true },
  { name: "label", label: "Headline", hint: "What you do, like Backend Engineer." },
  { name: "email", label: "Email" },
  { name: "phone", label: "Phone" },
  { name: "location.city", label: "City" },
  { name: "location.region", label: "State or region" },
];

function Contact({ countries, onRemove, ...props }: Edit & { onRemove: OnRemove; countries: Country[] }) {
  const { editing, onEdit } = props;
  const { profiles, location } = editing.document.basics;
  const [here, setHere] = useState<number>();
  return (
    <div className={cx(PAIR, "pt-3")}>
      {CONTACT.map((line) => (
        <Value key={line.name} {...props} path={`basics.${line.name}`} line={line} />
      ))}
      <Checked path="basics.location.countryCode" name="Country" {...props} className={WHOLE}>
        {(label) => (
          <Field label={label}>
            {(control) => (
              <Select
                {...control}
                value={location.countryCode ?? ""}
                onChange={(event) =>
                  onEdit(written(editing, "basics.location.countryCode", event.target.value || null))
                }
              >
                <option value="">Not on the resume</option>
                {countries.map(({ code, name }) => (
                  <option key={code} value={code}>
                    {name}
                  </option>
                ))}
              </Select>
            )}
          </Field>
        )}
      </Checked>
      <Value {...props} path="basics.url" line={{ name: "url", label: "Website" }} />
      <fieldset className="col-span-2 min-w-0">
        <legend>Links</legend>
        <ul className="grid grid-cols-1 gap-2">
          {profiles.map((profile, at) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: a row has nothing else of its own, and its text is not kept in it
            <li key={at} className="group flex flex-wrap items-center gap-x-2" onFocus={() => setHere(at)}>
              <TextInput
                id={placeId(`basics.profiles.${at}`)}
                className="min-w-0 flex-1"
                aria-label={`Link ${at + 1}`}
                inputMode="url"
                autoCapitalize="none"
                maxLength={400}
                placeholder="linkedin.com/in/your-name"
                value={profile.url}
                onChange={(event) => onEdit(written(editing, `basics.profiles.${at}`, linkOf(event.target.value)))}
              />
              <Arrange
                name={profile.url || `link ${at + 1}`}
                at={at}
                of={profiles.length}
                className={inRow(here === at)}
                onMove={(step) => onEdit(moved(editing, "basics.profiles", at, step))}
                onRemove={() => {
                  onRemove("basics.profiles", at, profile.url || "The link");
                  focusSoon(profiles.length > 1 ? placeId(`basics.profiles.${Math.max(0, at - 1)}`) : "add-link");
                }}
              />
            </li>
          ))}
        </ul>
        {profiles.length < MOST_LINKS && (
          <Button
            size="sm"
            id="add-link"
            className="mt-3"
            onClick={() => {
              onEdit(added(editing, "basics.profiles", linkOf("")));
              focusSoon(placeId(`basics.profiles.${profiles.length}`));
            }}
          >
            Add a link
          </Button>
        )}
      </fieldset>
    </div>
  );
}

/** After React has drawn what the press made. */
const focusSoon = (id: string) => requestAnimationFrame(() => document.getElementById(id)?.focus());

function Entries({ section, onRemove, ...props }: Edit & { section: Section; onRemove: OnRemove }) {
  const { editing, onEdit } = props;
  const { list } = section;
  const entries = editing.document[list];
  return (
    <Part
      title={section.title}
      add={
        entries.length < section.max && (
          <Button
            size="sm"
            id={`add-${list}`}
            onClick={() => {
              onEdit(added(editing, list, section.blank));
              requestAnimationFrame(() => goTo(`${list}.${entries.length}.${section.lines[0]?.name}`));
            }}
          >
            {section.add}
          </Button>
        )
      }
    >
      <ol className="empty:hidden">
        {entries.map((entry, at) => {
          const path = `${list}.${at}`;
          const isOpen = editing.open.includes(path);
          const [name, more] = section.says(entry);
          const guesses = guessesIn(editing, path);
          const points = "highlights" in entry ? entry.highlights : [];
          const open = () => onEdit(unfolded(editing, path));
          const fold = () =>
            isOpen ? onEdit({ ...editing, open: editing.open.filter((one) => one !== path) }) : open();
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: every value an entry shows comes from the document
            <li key={at} className="group/entry relative py-3 last:pb-0">
              <button
                type="button"
                id={`fold-${path}`}
                aria-expanded={isOpen}
                onClick={fold}
                className="group/fold flex w-full items-baseline gap-4 text-left pointer-coarse:min-h-11"
              >
                <span className="min-w-0 flex-1 leading-snug">
                  <span className="block">
                    <Marked guesses={isOpen ? [] : guesses}>{name || "Nothing written yet"}</Marked>
                  </span>
                  {more && (
                    <span className="mt-0.5 block text-muted">
                      <Marked guesses={isOpen ? [] : guesses}>{more}</Marked>
                    </span>
                  )}
                </span>
                {guesses.length > 0 && !isOpen && <span className="sr-only">, {guesses.length} to check</span>}
                <span className="link group-hover/fold:text-wait group-hover/fold:decoration-current">
                  {isOpen ? "Done" : "Edit"}
                </span>
              </button>
              <Arrange
                name={name || "this entry"}
                at={at}
                of={entries.length}
                onMove={(step) => onEdit(moved(editing, list, at, step))}
                onRemove={() => {
                  onRemove(list, at, name || "The entry");
                  focusSoon(entries.length > 1 ? `fold-${list}.${Math.min(at, entries.length - 2)}` : `add-${list}`);
                }}
                className={cx(
                  "absolute top-2.5 right-12 bg-ground pl-2 group-focus-within/entry:opacity-100 group-hover/entry:opacity-100",
                  isOpen ? "pointer-coarse:static pointer-coarse:-ml-3 pointer-coarse:pl-0" : "pointer-coarse:hidden",
                )}
              />
              {!isOpen && points.some((point) => point.trim()) && (
                <ul className="mt-2 grid gap-1">
                  {points.map((point, index) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the text comes from the document
                    <li key={index} className="leading-snug">
                      {/* The mouse goes right to the words it is pressed on. The keyboard opens the entry by its name. */}
                      <button
                        type="button"
                        tabIndex={-1}
                        className="grid w-full cursor-text grid-cols-[auto_minmax(0,1fr)] content-center gap-3 rounded-sm text-left hover:bg-hover pointer-coarse:min-h-11"
                        onClick={() => {
                          open();
                          requestAnimationFrame(() => goTo(`${path}.highlights.${index}`));
                        }}
                      >
                        <Dot />
                        <span>
                          <Marked guesses={editing.unsure.includes(`${path}.highlights.${index}`) ? [point] : []}>
                            {point}
                          </Marked>
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {isOpen && (
                <div className="pt-4 pb-3">
                  <div className={PAIR}>
                    {section.lines.map((line) => (
                      <Value key={line.name} {...props} path={`${path}.${line.name}`} line={line} />
                    ))}
                  </div>
                  {"highlights" in entry && (
                    <Points {...props} onRemove={onRemove} path={`${path}.highlights`} points={entry.highlights} />
                  )}
                  {"keywords" in entry && <Skills {...props} path={`${path}.keywords`} skills={entry.keywords} />}
                </div>
              )}
            </li>
          );
        })}
      </ol>
    </Part>
  );
}

/** What stands in an entry and is a guess, in the words that are shown for it. */
const guessesIn = ({ document, unsure }: Editing, path: string) =>
  unsure.flatMap((one) => {
    const value = one.startsWith(`${path}.`) && valueAt(document, one);
    if (!value) return [];
    return typeof value === "string" ? [/^\d{4}(-\d\d)?$/.test(value) ? month(value, "en") : value] : [""];
  });

/** Words with a dotted line under what is a guess. */
function Marked({ guesses, children }: { guesses: string[]; children: string }) {
  const guess = guesses.find((one) => one && children.includes(one));
  if (!guess) return children;
  const [before = "", ...after] = children.split(guess);
  return (
    <>
      <Marked guesses={guesses.filter((one) => one !== guess)}>{before}</Marked>
      <mark className="bg-transparent text-inherit underline decoration-1 decoration-wait decoration-dotted underline-offset-4">
        {guess}
      </mark>
      <Marked guesses={guesses.filter((one) => one !== guess)}>{after.join(guess)}</Marked>
    </>
  );
}

const Dot = () => <span aria-hidden="true" className="mt-[0.62em] block size-1 shrink-0 rounded-full bg-current" />;

/** Up, down and away, in sight while the mouse or the focus is on the row. After a move the focus stays on what was moved, so it can go further. */
function Arrange({
  name,
  at,
  of,
  onMove,
  onRemove,
  className,
}: {
  name: string;
  at: number;
  of: number;
  onMove: (step: 1 | -1) => void;
  onRemove: () => void;
  className: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const go = (step: 1 | -1) => {
    const row = box.current?.closest("li");
    const other = step < 0 ? row?.previousElementSibling : row?.nextElementSibling;
    onMove(step);
    // The row that is now where the entry went. Its own arrow may have ended there.
    requestAnimationFrame(() => {
      const [up, down] = other?.querySelectorAll<HTMLButtonElement>(":scope [data-move]") ?? [];
      const [wanted, instead] = step < 0 ? [up, down] : [down, up];
      (wanted?.disabled ? instead : wanted)?.focus();
    });
  };
  const button = (sign: Sign, does: string, press: () => void, off?: boolean) => (
    <button
      type="button"
      data-move={sign === "close" ? undefined : ""}
      className="grid size-8 place-items-center rounded-sm hover:bg-open disabled:opacity-30 pointer-coarse:size-11"
      disabled={off}
      onClick={press}
      aria-label={`${does} ${name}${sign === "close" ? "" : ` ${sign}`}`}
    >
      <Drawn sign={sign} className="size-4.5" />
    </button>
  );
  return (
    <div
      ref={box}
      className={cx("flex shrink-0 opacity-0 focus-within:opacity-100 pointer-coarse:opacity-100", className)}
    >
      {of > 1 && (
        <>
          {button("up", "Move", () => go(-1), at === 0)}
          {button("down", "Move", () => go(1), at === of - 1)}
        </>
      )}
      {button("close", "Remove", onRemove)}
    </div>
  );
}

/** Beside a row with the mouse. A phone has no room there: only the row last written in has them, on a line below. */
const inRow = (here: boolean) =>
  cx(
    "group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:basis-full pointer-coarse:justify-end",
    !here && "pointer-coarse:hidden",
  );

/** What someone did in a job, a line each. Enter begins the next, Backspace takes an empty one away, Alt and an arrow move it. */
function Points({
  editing,
  onEdit,
  onRemove,
  path,
  points,
}: Edit & { onRemove: OnRemove; path: string; points: string[] }) {
  const say = useSay();
  const [here, setHere] = useState<number>();
  const id = (at: number) => placeId(`${path}.${at}`);
  const set = (now: string[], focus?: number) => {
    onEdit(written(editing, path, now));
    if (focus !== undefined) focusSoon(id(focus));
  };
  const swap = (at: number, step: 1 | -1) => {
    onEdit(moved(editing, path, at, step));
    focusSoon(id(Math.min(points.length - 1, Math.max(0, at + step))));
  };
  const pressed = (event: KeyboardEvent<HTMLTextAreaElement>, at: number) => {
    if (event.nativeEvent.isComposing) return;
    const step = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : null;
    if (event.altKey && step) swap(at, step);
    else if (event.key === "Enter" && points.length < MOST_POINTS) {
      const { selectionStart: start, selectionEnd: end, value } = event.currentTarget;
      set(points.toSpliced(at, 1, value.slice(0, start).trimEnd(), value.slice(end).trimStart()), at + 1);
    } else if (event.key === "Backspace" && points[at] === "" && points.length > 1)
      set(points.toSpliced(at, 1), Math.max(0, at - 1));
    else if (event.key !== "Enter") return;
    event.preventDefault();
  };
  const take = (at: number, marked: [number, number], text: string, from = points) => {
    const { points: now, last, left } = pastedAt(from, at, marked, text);
    set(now, last);
    if (left > 0) say(`A job takes ${MOST_POINTS} points. ${left} of these did not fit.`, { bad: true });
  };
  // Not left to the browser, which cuts all of it to the length of one point.
  const pasted = (event: ClipboardEvent<HTMLTextAreaElement>, at: number) => {
    const text = event.clipboardData.getData("text").trim();
    if (!text.includes("\n")) return;
    event.preventDefault();
    take(at, [event.currentTarget.selectionStart, event.currentTarget.selectionEnd], text);
  };
  return (
    <fieldset className="mt-6 min-w-0">
      <legend>What you did there, a point for each</legend>
      <ul className="grid grid-cols-1 gap-1.5">
        {points.map((point, at) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: the text comes from the document
          <li key={at} className="group flex flex-wrap items-start gap-x-3" onFocus={() => setHere(at)}>
            <span className="mt-1.5">
              <Dot />
            </span>
            <TextArea
              id={id(at)}
              aria-label={`Point ${at + 1}`}
              rows={1}
              maxLength={MOST_IN_POINT}
              className="min-h-9! min-w-0 flex-1 py-1.5! leading-5.5! pointer-coarse:min-h-11!"
              value={point}
              onKeyDown={(event) => pressed(event, at)}
              onPaste={(event) => pasted(event, at)}
              onChange={(event) => {
                const { value } = event.target;
                // Text put in without a paste, by a drop or by voice, may have lines too.
                if (value.includes("\n")) take(at, [0, 0], value, points.with(at, ""));
                else set(points.with(at, value));
              }}
            />
            <Arrange
              name={`point ${at + 1}`}
              at={at}
              of={points.length}
              className={inRow(here === at)}
              onMove={(step) => onEdit(moved(editing, path, at, step))}
              onRemove={() => {
                if (point.trim()) onRemove(path, at, `Point ${at + 1}`);
                else onEdit(removed(editing, path, at));
                focusSoon(points.length > 1 ? id(Math.max(0, at - 1)) : `add-${path}`);
              }}
            />
          </li>
        ))}
      </ul>
      {points.length < MOST_POINTS && (
        <Button size="sm" id={`add-${path}`} className="mt-3" onClick={() => set([...points, ""], points.length)}>
          Add a point
        </Button>
      )}
    </fieldset>
  );
}

function Skills({ editing, onEdit, path, skills }: Edit & { path: string; skills: string[] }) {
  const [typed, setTyped] = useState(skills.join(", "));
  // What was typed is shown while it means the same, so that a comma just written does not go away.
  const shown = JSON.stringify(skillsIn(typed)) === JSON.stringify(skills) ? typed : skills.join(", ");
  return (
    <Field label="Skills" hint="With commas between them, the ones that matter most first." className="mt-5">
      {(control) => (
        <div id={placeId(path)}>
          <TextArea
            {...control}
            className="min-h-9!"
            rows={2}
            value={shown}
            onChange={(event) => {
              setTyped(event.target.value);
              onEdit(written(editing, path, skillsIn(event.target.value)));
            }}
          />
        </div>
      )}
    </Field>
  );
}

/** One value with its label. A guess is marked until the person changes it or says that it is right. */
function Value({ path, line, ...props }: Edit & { path: string; line: Line }) {
  const { editing, onEdit } = props;
  const value = (valueAt(editing.document, path) as string | null) ?? "";
  const set = (text: string) => onEdit(written(editing, path, text || (line.required ? "" : null)));
  // Two dates, or a city and its state, share a line on a phone too.
  const isShort = line.kind === "month" || line.name.startsWith("location.");
  const wide = line.kind === "long" ? "col-span-2" : isShort ? undefined : WHOLE;
  return (
    <Checked path={path} name={line.label} {...props} className={wide}>
      {(label) =>
        line.kind === "month" ? (
          <Month label={label} hint={line.hint} goesOn={line.goesOn} value={value} onChange={set} />
        ) : (
          <Field label={label} hint={line.hint}>
            {(control) => {
              const shared = {
                ...control,
                maxLength: line.max ?? 400,
                value,
                autoComplete: "off",
                onChange: (event: { target: { value: string } }) => set(event.target.value),
              };
              return line.kind === "long" ? <TextArea {...shared} /> : <TextInput {...shared} />;
            }}
          </Field>
        )
      }
    </Checked>
  );
}

function Checked({
  path,
  name,
  editing,
  onEdit,
  className,
  children,
}: Edit & {
  path: string;
  name: string;
  className?: string;
  children: (label: ReactNode) => ReactNode;
}) {
  const isGuess = editing.unsure.includes(path);
  const isNext = editing.unsure[0] === path;
  /** On to the next one, so that all of them can be checked without looking for them. */
  const right = () => {
    const next = editing.unsure[editing.unsure.indexOf(path) + 1];
    const now = { ...editing, unsure: checked(editing.unsure, path) };
    onEdit(next ? unfolded(now, next) : now);
    requestAnimationFrame(() => goTo(next ?? path));
  };
  return (
    <div id={placeId(path)} className={cx("@container relative min-w-0", isGuess && MARKER, className)}>
      {children(
        isGuess ? (
          <>
            {name}
            <span className="sr-only">, read from your PDF, please check</span>
          </>
        ) : (
          name
        ),
      )}
      {isGuess && !isNext && (
        // It makes way for the button, which stands in the same place.
        <span
          aria-hidden="true"
          className="pointer-events-none absolute top-0 right-0 text-sm text-wait leading-6 group-focus-within/guess:opacity-0 group-hover/guess:opacity-0"
        >
          guess
        </span>
      )}
      {isGuess && (
        <button
          type="button"
          onClick={right}
          className={cx(
            "link absolute top-0 right-0 pointer-coarse:-top-2.5 pointer-coarse:min-h-11 group-focus-within/guess:opacity-100 group-hover/guess:opacity-100",
            // Unseen it takes no tap either: that one would be meant for the field.
            !isNext &&
              "pointer-events-none opacity-0 group-focus-within/guess:pointer-events-auto group-hover/guess:pointer-events-auto",
          )}
        >
          {/* Beside the name of a narrow field there is room for one word. */}
          <span className="@max-[15rem]:hidden">This is right</span>
          <span className="@min-[15rem]:hidden">Right</span>
          <span className="sr-only">: {name}</span>
        </button>
      )}
    </div>
  );
}

/** A month or a year, typed the way people write it. The document keeps "2022-03". */
function Month({
  label,
  hint,
  goesOn,
  value,
  onChange,
}: {
  label: ReactNode;
  hint?: string;
  goesOn?: boolean;
  value: string;
  onChange: (value: string) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const [wrong, setWrong] = useState(false);
  const isEmpty = (text: string) => !text.trim() || (goesOn && STILL.test(text.trim()));
  // Another entry may have moved into this place.
  useEffect(() => {
    setTyped((had) => (had !== null && (isoDate(had) ?? "") === value ? had : null));
    setWrong(false);
  }, [value]);
  return (
    <Field label={label} hint={hint} error={wrong ? "Write it like Mar 2022, 03/2022 or 2022." : null}>
      {(control) => (
        <TextInput
          {...control}
          autoComplete="off"
          maxLength={40}
          placeholder={goesOn ? "Present" : "Mar 2022"}
          value={typed ?? month(value, "en")}
          onChange={(event) => {
            const text = event.target.value;
            setTyped(text);
            setWrong(false);
            const read = isoDate(text);
            if (read || isEmpty(text)) onChange(read ?? "");
          }}
          onBlur={() => {
            const isRead = typed === null || isEmpty(typed) || isoDate(typed) !== undefined;
            setWrong(!isRead);
            if (isRead) setTyped(null);
          }}
        />
      )}
    </Field>
  );
}
