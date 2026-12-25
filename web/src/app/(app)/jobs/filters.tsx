"use client";

import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { DAYS, type Wanted } from "@/site/job-search";
import { plural } from "@/site/words";
import { Button } from "@/ui/button";
import { ChipsInput } from "@/ui/chips";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { Checkbox, Field, Select, Tick } from "@/ui/field";

interface Props {
  wanted: Wanted;
  onChange: (wanted: Wanted) => void;
  /** Keeps this search as the one the page opens with. Absent when it is that one already. */
  onSave?: () => void;
}

const TITLE_BOX = "titles";
const CHANGE = "change-search";
/** To the box of the titles, which a narrower screen has behind "Change". */
export function goToTitles() {
  const box = document.getElementById(TITLE_BOX);
  if (box?.checkVisibility()) return box.focus();
  document.getElementById(CHANGE)?.click();
  requestAnimationFrame(() => document.querySelector<HTMLElement>("dialog[open] input")?.focus());
}

const TITLES = { name: "title", max: 8, label: "Titles", empty: "Job title, like Backend Engineer" } as const;
const PLACES = { name: "place", max: 8, label: "Places", empty: "Place, like Austin, TX" } as const;
const WITHOUT = { name: "exclude", max: 20, label: "Without these words in the title", empty: "senior" } as const;
type Kind = typeof TITLES | typeof PLACES | typeof WITHOUT;

/** Escape gives the keys back to the list. */
const leave = (event: KeyboardEvent) => event.key === "Escape" && (event.target as HTMLElement).blur();

/** What and where, in fields beside the count of what was found. Where two of each have no room, what is looked for in
 * words, and a sheet to change it. */
export function Filters(props: Props) {
  const { wanted, onChange } = props;
  const change = (part: Partial<Wanted>) => onChange({ ...wanted, ...part });
  return (
    <search className="block min-w-0 flex-1">
      {/* biome-ignore lint/a11y/noStaticElementInteractions: it only hears Escape */}
      <div onKeyDown={leave} className="hidden items-center min-[77.5rem]:flex">
        <Box id={TITLE_BOX} kind={TITLES} wanted={wanted} change={change} />
        <Box id="places" kind={PLACES} wanted={wanted} change={change}>
          {/* biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control */}
          <label className="flex h-11 shrink-0 items-center gap-2 pl-1 pointer-coarse:h-12">
            <Checkbox checked={wanted.remote} onChange={(event) => change({ remote: event.target.checked })} />
            Remote
          </label>
        </Box>
      </div>
      <InWords {...props} />
    </search>
  );
}

/** The rest of the search: how far back, in what order, and what is left out. `children` is what can be done with it. */
export function MoreFilters({ children, ...props }: Props & { children?: ReactNode }) {
  const { wanted, onChange, onSave } = props;
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: it only hears Escape
    <div onKeyDown={leave} className="flex min-h-11 flex-wrap items-center gap-x-4">
      <Order {...props} />
      <Box
        id="without"
        kind={WITHOUT}
        wanted={wanted}
        change={(part) => onChange({ ...wanted, ...part })}
        before="Without"
        className="hidden min-w-56 flex-1 basis-0 min-[77.5rem]:block"
      />
      {children}
      {onSave && (
        <Button look="quiet" onClick={onSave} className="-mr-1.5 max-lg:hidden">
          Keep search
        </Button>
      )}
    </div>
  );
}

/**
 * One line high and as wide as what is in it. What does not fit is counted after the last that does, and shows over the
 * page while someone is there. The words in it speak for themselves, so its name is only read out.
 */
function Box({
  id,
  kind,
  before,
  wanted,
  change,
  className,
  children,
}: {
  id: string;
  kind: Kind;
  /** Said in front of the words, where they mean nothing alone. */
  before?: string;
  wanted: Wanted;
  change: (part: Partial<Wanted>) => void;
  className?: string;
  children?: ReactNode;
}) {
  const chips = useRef<HTMLDivElement>(null);
  const [below, setBelow] = useState(0);
  const [end, setEnd] = useState(0);
  const value = wanted[kind.name];
  // biome-ignore lint/correctness/useExhaustiveDependencies: counts again when there are others
  useEffect(() => {
    const all = chips.current?.firstElementChild;
    if (!all) return;
    const count = () => {
      const words = [...all.children].filter((one) => !one.matches("input")) as HTMLElement[];
      const top = words[0]?.offsetTop ?? 0;
      const last = words.findLast((one) => one.offsetTop <= top + 8);
      setBelow(last ? words.length - 1 - words.indexOf(last) : 0);
      setEnd(last ? last.offsetLeft + last.offsetWidth : 0);
    };
    count();
    const size = new ResizeObserver(count);
    size.observe(all);
    return () => size.disconnect();
  }, [value]);
  return (
    <div
      className={cx(
        "h-11 border-rule border-l pl-1 pointer-coarse:h-12",
        // The one with the most in it makes room for the others. Never below one in all, or the line outgrows the page.
        className ??
          (value.length > 2
            ? cx("shrink-60", children ? "min-w-80" : "min-w-56")
            : value.length === 2
              ? "min-w-0 shrink-7"
              : "min-w-0"),
      )}
    >
      <div className="group relative flex max-h-11 items-start overflow-hidden rounded bg-ground outline-wait pointer-coarse:max-h-12 has-[.chips:focus-within]:z-20 has-[.chips:focus-within]:max-h-none has-[.chips>div>input:focus]:outline-2">
        <label
          htmlFor={id}
          className={before ? "flex h-11 shrink-0 items-center pr-1 pl-2 text-muted pointer-coarse:h-12" : "sr-only"}
        >
          {before && <span aria-hidden="true">{before}</span>}
          <span className="sr-only">{kind.label}</span>
        </label>
        <div
          ref={chips}
          className={cx(
            "chips min-w-0 flex-1 [&>div]:border-0 [&>div]:bg-transparent [&>div]:focus-within:outline-none",
            // As wide as its words ask for: a box is measured by them.
            value.length > 0
              ? "[&_input]:w-12 [&_input]:min-w-11"
              : kind === TITLES
                ? "[&_input]:w-68"
                : "[&_input]:w-46",
            below > 0 && "[&>div]:pr-9",
          )}
        >
          <ChipsInput
            control={{ id }}
            value={value}
            onChange={(next) => change({ [kind.name]: next })}
            max={kind.max}
            commas={kind !== PLACES}
            placeholder={value.length > 0 ? "Add" : before ? "a word" : kind.empty}
          />
        </div>
        {below > 0 && (
          <span
            aria-hidden="true"
            style={{ left: end }}
            className="pointer-events-none absolute flex h-11 items-center pl-2 pointer-coarse:h-12 group-has-[.chips:focus-within]:invisible"
          >
            +{below}
          </span>
        )}
        {children}
      </div>
    </div>
  );
}

const Days = () =>
  DAYS.map((days) => (
    <option key={days} value={days}>
      {days === 1 ? "Last 24 hours" : `Last ${days} days`}
    </option>
  ));

/** A choice among words, without a box. */
const WORD =
  "[&>select]:field-sizing-content [&>select]:border-0 [&>select]:bg-transparent [&>select]:pr-5.5 [&>select]:pl-1.5 [&>select]:hover:bg-hover [&>select]:focus-visible:outline-2 [&>svg]:right-1";

/** How far back and in what order. Where the search is in words, the days are asked for with the rest of it. */
function Order({ wanted, onChange }: Props) {
  return (
    <div className="mr-auto -ml-1.5 flex gap-1.5 min-[77.5rem]:mr-0">
      <Select
        aria-label="Posted"
        value={wanted.postedWithinDays}
        onChange={(event) => onChange({ ...wanted, postedWithinDays: Number(event.target.value) })}
        className={cx(WORD, "hidden min-[77.5rem]:block")}
      >
        <Days />
      </Select>
      <Select
        aria-label="Order"
        value={wanted.sort}
        onChange={(event) => onChange({ ...wanted, sort: event.target.value === "newest" ? "newest" : "relevance" })}
        className={WORD}
      >
        <option value="relevance">Best match</option>
        <option value="newest">Newest</option>
      </Select>
    </div>
  );
}

function InWords(props: Props) {
  const [open, setOpen] = useState(false);
  const { wanted, onChange, onSave } = props;
  const change = (part: Partial<Wanted>) => onChange({ ...wanted, ...part });
  const places = [...wanted.place, ...(wanted.remote ? ["remote"] : [])].join("; ") || "Anywhere";
  const without = wanted.exclude.length > 0 ? `, without ${wanted.exclude.join(", ")}` : "";
  const chips = (label: string, kind: Kind) => (
    <Field label={label}>
      {(control) => (
        <ChipsInput
          control={control}
          value={wanted[kind.name]}
          onChange={(next) => change({ [kind.name]: next })}
          max={kind.max}
          commas={kind !== PLACES}
          placeholder={wanted[kind.name].length > 0 ? "Add" : kind.empty}
        />
      )}
    </Field>
  );
  return (
    <>
      <button
        id={CHANGE}
        type="button"
        onClick={() => setOpen(true)}
        className="flex min-h-12 w-full items-center justify-end gap-3 text-left min-[77.5rem]:hidden"
      >
        <span className="min-w-0 flex-1 text-sm leading-snug">
          <span className="block truncate">{wanted.title.join(", ") || "Any title"}</span>
          <span className="block truncate text-muted">
            {places}, last {plural(wanted.postedWithinDays, "day")}
            {without}
          </span>
        </span>
        <span className="link">Change</span>
      </button>
      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title="What you look for"
        actions={
          <>
            <Button look="main" onClick={() => setOpen(false)} className="max-sm:flex-1">
              Show jobs
            </Button>
            {onSave && (
              <Button look="quiet" onClick={onSave}>
                Keep search
              </Button>
            )}
          </>
        }
      >
        <div className="grid gap-5">
          {chips("Titles", TITLES)}
          <div>
            {chips("Places", PLACES)}
            <div className="mt-1.5">
              <Tick checked={wanted.remote} onChange={(event) => change({ remote: event.target.checked })}>
                Remote
              </Tick>
            </div>
          </div>
          {chips("Leave out titles with", WITHOUT)}
          <Field label="Posted">
            {(control) => (
              <Select
                {...control}
                value={wanted.postedWithinDays}
                onChange={(event) => change({ postedWithinDays: Number(event.target.value) })}
              >
                <Days />
              </Select>
            )}
          </Field>
        </div>
      </Dialog>
    </>
  );
}
