"use client";

import { useState } from "react";
import { CURRENCIES, EMPLOYMENTS, FIELDS, LEVELS, type Search, WORKPLACES } from "@/contract/schema";
import { LISTS, payIn, type Wanted } from "@/site/job-search";
import { ChipsInput } from "./chips";
import { cx } from "./cx";
import { Field, Select, TextInput, Tick } from "./field";

// The parts of a search, each as something to fill in. The job page shows them one by one, a phone all of them.

export type Change = (part: Partial<Wanted>) => void;

// A place and a company have commas of their own: "Austin, TX", "Example, Inc.".
export const TITLES = {
  name: "title",
  commas: true,
  ...LISTS.title,
  label: "Titles",
  empty: "Job title, like Backend Engineer",
} as const;
export const PLACES = {
  name: "place",
  commas: false,
  ...LISTS.place,
  label: "Places",
  empty: "Place, like Austin, TX",
} as const;
const ONLY = {
  name: "company",
  commas: false,
  ...LISTS.company,
  label: "Only these companies",
  empty: "Company",
} as const;
const NOT_AT = {
  name: "excludeCompany",
  commas: false,
  ...LISTS.excludeCompany,
  label: "Not these companies",
  empty: "Company",
} as const;
const WITHOUT = {
  name: "exclude",
  commas: true,
  ...LISTS.exclude,
  label: "Not with these words in the title",
  empty: "senior",
} as const;
type Kind = typeof TITLES | typeof PLACES | typeof ONLY | typeof NOT_AT | typeof WITHOUT;

export const WAYS: Record<Search["workplace"][number], string> = {
  remote: "Remote",
  hybrid: "Hybrid",
  onsite: "On site",
};
export const LEVEL: Record<Search["level"][number], string> = {
  internship: "Internship",
  entry: "Entry",
  mid: "Mid",
  senior: "Senior",
};
export const EMPLOYMENT: Record<Search["employment"][number], string> = {
  full_time: "Full-time",
  part_time: "Part-time",
  contract: "Contract",
};
export const FIELD: Record<Search["field"][number], string> = {
  software: "Software",
  data: "Data",
  product: "Product",
  design: "Design",
  it: "IT",
  engineering: "Engineering",
  research: "Research",
  marketing: "Marketing",
  sales: "Sales",
  operations: "Operations",
  people: "People and HR",
  finance: "Finance",
  consulting: "Consulting",
  legal: "Legal",
  healthcare: "Healthcare",
  education: "Education",
};

export interface Part {
  wanted: Wanted;
  change: Change;
}

function Ticks<One extends string>({
  names,
  all,
  value,
  onChange,
  hints,
  look,
}: {
  names: Record<One, string>;
  all: readonly One[];
  value: One[];
  onChange: (value: One[]) => void;
  hints?: Partial<Record<One, string>>;
  look?: "two" | "row";
}) {
  return (
    <div
      className={cx(
        "-my-1.5",
        look === "two" && "grid grid-cols-2 gap-x-4",
        look === "row" && "flex flex-wrap gap-x-8",
      )}
    >
      {all.map((one) => (
        <Tick
          key={one}
          checked={value.includes(one)}
          hint={hints?.[one]}
          onChange={(event) =>
            onChange(event.target.checked ? [...value, one] : value.filter((other) => other !== one))
          }
        >
          {names[one]}
        </Tick>
      ))}
    </div>
  );
}

export const Workplace = ({ wanted, change, row }: Part & { row?: boolean }) => (
  <Ticks
    names={WAYS}
    all={WORKPLACES}
    value={wanted.workplace}
    onChange={(workplace) => change({ workplace })}
    hints={wanted.place.length > 0 ? { remote: "From anywhere in the country" } : undefined}
    look={row ? "row" : undefined}
  />
);
export const Levels = ({ wanted, change }: Part) => (
  <Ticks names={LEVEL} all={LEVELS} value={wanted.level} onChange={(level) => change({ level })} />
);
export const Employments = ({ wanted, change }: Part) => (
  <Ticks
    names={EMPLOYMENT}
    all={EMPLOYMENTS}
    value={wanted.employment}
    onChange={(employment) => change({ employment })}
  />
);
export const Fields = ({ wanted, change }: Part) => (
  <Ticks names={FIELD} all={FIELDS} value={wanted.field} onChange={(field) => change({ field })} look="two" />
);

export function Pay({ wanted, change }: Part) {
  // As they write it until they leave the box, then as it was read.
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <Field label="Pay a year, at least" hint="Leaves out jobs that do not say what they pay.">
      {(control) => (
        <div className="flex gap-2">
          <TextInput
            {...control}
            inputMode="numeric"
            autoComplete="off"
            placeholder="80,000"
            maxLength={14}
            value={typed ?? (wanted.payFrom > 0 ? wanted.payFrom.toLocaleString("en-US") : "")}
            onChange={(event) => {
              setTyped(event.target.value);
              change({ payFrom: payIn(event.target.value) });
            }}
            onBlur={() => setTyped(null)}
            className="nums"
          />
          <Select
            aria-label="Currency"
            value={wanted.payCurrency}
            onChange={(event) => change({ payCurrency: event.target.value as Wanted["payCurrency"] })}
            className="w-26 shrink-0"
          >
            {CURRENCIES.map((one) => (
              <option key={one}>{one}</option>
            ))}
          </Select>
        </div>
      )}
    </Field>
  );
}

export const TheRest = ({ wanted, change }: Part) => (
  <div className="grid gap-4">
    <Words kind={ONLY} wanted={wanted} change={change} />
    <Words kind={NOT_AT} wanted={wanted} change={change} />
    <Words kind={WITHOUT} wanted={wanted} change={change} />
    <div className="-my-1.5">
      <Tick
        checked={wanted.visa}
        onChange={(event) => change({ visa: event.target.checked })}
        hint="Employers in the United States that sponsored an H-1B before"
      >
        I need visa sponsorship
      </Tick>
      <Tick
        checked={wanted.noClearance}
        onChange={(event) => change({ noClearance: event.target.checked })}
        hint="Leaves out jobs that ask for them"
      >
        No security clearance or US citizenship
      </Tick>
    </div>
  </div>
);

export const Words = ({ kind, wanted, change }: Part & { kind: Kind }) => (
  <Field label={kind.label}>
    {(control) => (
      <ChipsInput
        control={control}
        value={wanted[kind.name]}
        onChange={(next) => change({ [kind.name]: next })}
        max={kind.max}
        longest={kind.longest}
        commas={kind.commas}
        placeholder={wanted[kind.name].length > 0 ? "Add" : kind.empty}
      />
    )}
  </Field>
);
