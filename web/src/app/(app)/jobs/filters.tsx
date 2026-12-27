"use client";

import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { DAYS, isSameSearch, NO_FILTERS, type Wanted } from "@/site/job-search";
import { plural } from "@/site/words";
import { Button } from "@/ui/button";
import { ChipsInput } from "@/ui/chips";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { Field, Select } from "@/ui/field";
import { Menu } from "@/ui/menu";
import {
  type Change,
  EMPLOYMENT,
  Employments,
  FIELD,
  Fields,
  LEVEL,
  Levels,
  type Part,
  Pay,
  PLACES,
  TheRest,
  TITLES,
  WAYS,
  Words,
  Workplace,
} from "@/ui/search-parts";

interface Props {
  wanted: Wanted;
  /** Looks again, with this part changed. */
  onChange: Change;
  /** The search the page opens with. */
  saved: Wanted;
  onSave: (wanted: Wanted) => void;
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

/** "Remote", "Remote and 1 more", or null when nothing is chosen. */
function chosen<One extends string>(value: One[], names: Record<One, string>): string | null {
  const first = (Object.keys(names) as One[]).find((one) => value.includes(one));
  if (!first) return null;
  return value.length === 1 ? names[first] : `${names[first]} and ${value.length - 1} more`;
}

/** Pay in few letters: "$120k", "€95.5k". */
const inShort = ({ payFrom, payCurrency }: Wanted) =>
  new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: payCurrency,
    notation: "compact",
    maximumFractionDigits: 1,
  })
    .format(payFrom)
    .replace("K", "k");

const moreOf = ({ company, excludeCompany, exclude, visa, noClearance }: Wanted) =>
  [company.length, excludeCompany.length, exclude.length, visa, noClearance].filter(Boolean).length;

/** Every way of working. That leaves nothing out: it adds the remote jobs of the country. */
const isEverywhere = ({ workplace }: Wanted) => workplace.length === Object.keys(WAYS).length;

/** How many filters are on. Several choices in one of them are one. */
export const countFilters = (wanted: Wanted) =>
  [
    wanted.workplace.length > 0 && !isEverywhere(wanted),
    wanted.level.length,
    wanted.employment.length,
    wanted.field.length,
    wanted.payFrom,
  ].filter(Boolean).length + moreOf(wanted);

/** Escape gives the keys back to the list. */
const leave = (event: KeyboardEvent) => event.key === "Escape" && (event.target as HTMLElement).blur();

/** What and where, in fields beside the count of what was found. Where two of each have no room, what is looked for in
 * words, and a sheet to change it. */
export function Filters(props: Props) {
  const { wanted, onChange } = props;
  return (
    <search className="block min-w-0 flex-1">
      {/* biome-ignore lint/a11y/noStaticElementInteractions: it only hears Escape */}
      <div onKeyDown={leave} className="hidden items-center min-[77.5rem]:flex">
        <Box id={TITLE_BOX} kind={TITLES} wanted={wanted} change={onChange} />
        <Box id="places" kind={PLACES} wanted={wanted} change={onChange} />
        <Order wanted={wanted} change={onChange} className="ml-auto pl-4" />
      </div>
      <InWords {...props} />
    </search>
  );
}

/** The filters, each in words that say what is chosen in it, and the order. `children` is what can be done with the list. */
export function MoreFilters({ children, ...props }: Props & { children?: ReactNode }) {
  const { wanted, onChange, saved, onSave } = props;
  const count = countFilters(wanted);
  return (
    <div className="flex min-h-11 flex-wrap items-center gap-x-4">
      <search
        aria-label="Filters"
        className="mr-auto -ml-1.5 hidden flex-wrap items-center gap-x-1.5 min-[77.5rem]:flex"
      >
        <Select
          aria-label="Posted"
          value={wanted.postedWithinDays}
          onChange={(event) => onChange({ postedWithinDays: Number(event.target.value) })}
          className={WORD}
        >
          <Days />
        </Select>
        <One
          {...props}
          name="Workplace"
          words={isEverywhere(wanted) ? "Remote too" : chosen(wanted.workplace, WAYS)}
          clear={["workplace"]}
        >
          {(draft, set) => <Workplace wanted={draft} change={set} />}
        </One>
        <One {...props} name="Field" words={chosen(wanted.field, FIELD)} clear={["field"]} wide>
          {(draft, set) => <Fields wanted={draft} change={set} />}
        </One>
        <One {...props} name="Level" words={chosen(wanted.level, LEVEL)} clear={["level"]}>
          {(draft, set) => <Levels wanted={draft} change={set} />}
        </One>
        <One {...props} name="Type" words={chosen(wanted.employment, EMPLOYMENT)} clear={["employment"]}>
          {(draft, set) => <Employments wanted={draft} change={set} />}
        </One>
        <One {...props} name="Pay" words={wanted.payFrom > 0 ? `From ${inShort(wanted)}` : null} clear={["payFrom"]}>
          {(draft, set) => <Pay wanted={draft} change={set} />}
        </One>
        <One
          {...props}
          name="More"
          words={moreOf(wanted) > 0 ? `${moreOf(wanted)} more` : null}
          clear={["company", "excludeCompany", "exclude", "visa", "noClearance"]}
          wide
        >
          {(draft, set) => <TheRest wanted={draft} change={set} />}
        </One>
        {count > 0 && (
          <Button look="quiet" onClick={() => onChange(NO_FILTERS)}>
            Clear all
          </Button>
        )}
      </search>
      <Order wanted={wanted} change={onChange} className="mr-auto -ml-1.5 min-[77.5rem]:hidden" />
      {children}
      {!isSameSearch(wanted, saved) && (
        <Button look="quiet" onClick={() => onSave(wanted)} className="-mr-1.5 max-lg:hidden">
          Keep search
        </Button>
      )}
    </div>
  );
}

const Order = ({ wanted, change, className }: Part & { className: string }) => (
  <Select
    aria-label="Order"
    value={wanted.sort}
    onChange={(event) => change({ sort: event.target.value === "newest" ? "newest" : "relevance" })}
    className={cx(WORD, "shrink-0", className)}
  >
    <option value="relevance">Best match</option>
    <option value="newest">Newest</option>
  </Select>
);

/** One filter. What is ticked in it is looked for when it closes, in one search and not in one for every tick. */
function One({
  name,
  words,
  clear,
  wanted,
  onChange,
  wide,
  children,
}: Pick<Props, "wanted" | "onChange"> & {
  name: string;
  /** What is chosen in it, or null. */
  words: string | null;
  clear: (keyof typeof NO_FILTERS)[];
  wide?: boolean;
  children: (draft: Wanted, change: Change) => ReactNode;
}) {
  const { draft, change, open, close } = useDraft(wanted, onChange);
  return (
    <Menu name={name} words={words ?? name} on={words !== null} onOpen={open} onClose={close} wide={wide}>
      {(shut) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            shut();
          }}
        >
          {children(draft, change)}
          <div className="mt-3 flex items-center gap-2">
            <Button look="main" size="sm" type="submit">
              Show jobs
            </Button>
            {clear.some((part) => String(draft[part]) !== String(NO_FILTERS[part])) && (
              <Button
                look="quiet"
                size="sm"
                onClick={() => {
                  change(Object.fromEntries(clear.map((part) => [part, NO_FILTERS[part]])));
                  shut();
                }}
              >
                Clear
              </Button>
            )}
          </div>
        </form>
      )}
    </Menu>
  );
}

/**
 * What is being chosen, until it is looked for. Only what was changed here is passed on: the rest may have been changed
 * elsewhere since. The last word typed is kept while it closes, so it is read then, and not from what was last drawn.
 */
function useDraft(wanted: Wanted, onChange: Change) {
  const changed = useRef<Partial<Wanted>>({});
  const [draft, setDraft] = useState(wanted);
  const now = () => ({ ...wanted, ...changed.current });
  return {
    draft,
    now,
    change: (part: Partial<Wanted>) => {
      changed.current = { ...changed.current, ...part };
      setDraft(now());
    },
    open: () => {
      changed.current = {};
      setDraft(wanted);
    },
    close: () => {
      if (!isSameSearch(now(), wanted)) onChange(changed.current);
    },
  };
}

/**
 * One line high and as wide as what is in it. What does not fit is counted after the last that does, and shows over the
 * page while someone is there. The words in it speak for themselves, so its name is only read out.
 */
function Box({ id, kind, wanted, change }: Part & { id: string; kind: typeof TITLES | typeof PLACES }) {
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
        value.length > 2 ? "min-w-56 shrink-60" : value.length === 2 ? "min-w-0 shrink-7" : "min-w-0",
      )}
    >
      <div className="group relative flex max-h-11 items-start overflow-hidden rounded bg-ground outline-wait pointer-coarse:max-h-12 has-[.chips:focus-within]:z-20 has-[.chips:focus-within]:max-h-none has-[.chips>div>input:focus]:outline-2">
        <label htmlFor={id} className="sr-only">
          {kind.label}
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
            longest={kind.longest}
            commas={kind.commas}
            placeholder={value.length > 0 ? "Add" : kind.empty}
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

function InWords({ wanted, onChange, saved, onSave }: Props) {
  const [open, setOpen] = useState(false);
  const { draft, now, change, open: begin, close } = useDraft(wanted, onChange);
  const filters = countFilters(wanted);
  const shut = () => {
    setOpen(false);
    close();
  };
  const group = (label: string, part: ReactNode) => (
    <fieldset>
      <legend className="mb-1.5 text-muted">{label}</legend>
      {part}
    </fieldset>
  );
  return (
    <>
      <button
        id={CHANGE}
        type="button"
        onClick={() => {
          begin();
          setOpen(true);
        }}
        className="flex min-h-12 w-full items-center justify-end gap-3 text-left min-[77.5rem]:hidden"
      >
        <span className="min-w-0 flex-1 text-sm leading-snug">
          <span className="block truncate">{wanted.title.join(", ") || "Any title"}</span>
          <span className="block truncate text-muted">
            {wanted.place.join("; ") || "Anywhere"}, last {plural(wanted.postedWithinDays, "day")}
          </span>
        </span>
        <span className="link">{filters > 0 ? plural(filters, "filter") : "Filters"}</span>
      </button>
      <Dialog
        open={open}
        onClose={shut}
        title="What you look for"
        sheet
        actions={
          <>
            <Button look="main" onClick={shut} className="max-sm:flex-1">
              Show jobs
            </Button>
            {countFilters(draft) > 0 && (
              <Button look="quiet" onClick={() => change(NO_FILTERS)}>
                Clear filters
              </Button>
            )}
            {!isSameSearch(draft, saved) && (
              <Button look="quiet" onClick={() => onSave(now())}>
                Keep search
              </Button>
            )}
          </>
        }
      >
        <div className="grid gap-6">
          <Words kind={TITLES} wanted={draft} change={change} />
          <Words kind={PLACES} wanted={draft} change={change} />
          <Field label="Posted">
            {(control) => (
              <Select
                {...control}
                value={draft.postedWithinDays}
                onChange={(event) => change({ postedWithinDays: Number(event.target.value) })}
              >
                <Days />
              </Select>
            )}
          </Field>
          {group("Workplace", <Workplace wanted={draft} change={change} />)}
          {group("Level", <Levels wanted={draft} change={change} />)}
          {group("Type", <Employments wanted={draft} change={change} />)}
          <Pay wanted={draft} change={change} />
          {group("Field", <Fields wanted={draft} change={change} />)}
          {group("More", <TheRest wanted={draft} change={change} />)}
        </div>
      </Dialog>
    </>
  );
}
