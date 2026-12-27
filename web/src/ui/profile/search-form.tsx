"use client";

import { useRouter } from "next/navigation";
import { type FormEvent, useState } from "react";
import type { Search } from "@/contract/schema";
import { saveSearch } from "@/site/actions/profile";
import { DAYS, savedSearch } from "@/site/job-search";
import { Button } from "../button";
import { ChipsInput } from "../chips";
import { Field, FieldError, Select } from "../field";
import { Workplace } from "../search-parts";
import { useSay } from "../toast";
import { useAct } from "../use-act";

/** The search the job page opens with. */
export function SearchForm({ search }: { search: Search }) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [wanted, setWanted] = useState(() => savedSearch(search));
  const [trouble, setTrouble] = useState<string | null>(null);
  const isTouched = JSON.stringify(wanted) !== JSON.stringify(savedSearch(search));
  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (wanted.title.length === 0) return setTrouble("Name at least one job title.");
    const answer = await run(() => saveSearch(wanted));
    if (!answer.ok) return setTrouble(answer.message);
    setTrouble(null);
    say("Search saved.");
    router.refresh();
  };
  return (
    <form onSubmit={save} className="@container">
      <div className="grid grid-cols-1 items-start gap-x-6 gap-y-4 @min-[44rem]:grid-cols-2">
        <Field label="Job titles" hint="Press Enter after each. Two or three close ones find the most." error={trouble}>
          {(control) => (
            <ChipsInput
              control={control}
              value={wanted.title}
              onChange={(title) => setWanted({ ...wanted, title })}
              max={8}
              placeholder={wanted.title.length > 0 ? "Add" : "Backend Engineer"}
            />
          )}
        </Field>
        <Field
          label="Places"
          optional
          hint="A city, a state or a country. Press Enter after each. Without one, jobs from everywhere."
        >
          {(control) => (
            <ChipsInput
              control={control}
              value={wanted.place}
              onChange={(place) => setWanted({ ...wanted, place })}
              max={8}
              commas={false}
              placeholder={wanted.place.length > 0 ? "Add" : "Austin, TX"}
            />
          )}
        </Field>
        <Field label="Leave out titles with" optional>
          {(control) => (
            <ChipsInput
              control={control}
              value={wanted.exclude}
              onChange={(exclude) => setWanted({ ...wanted, exclude })}
              max={20}
              placeholder={wanted.exclude.length > 0 ? "Add" : "senior, intern"}
            />
          )}
        </Field>
        <div className="flex flex-wrap items-end gap-x-6 gap-y-2">
          <Field label="Posted" className="flex-1">
            {(control) => (
              <Select
                {...control}
                value={wanted.postedWithinDays}
                onChange={(event) => setWanted({ ...wanted, postedWithinDays: Number(event.target.value) })}
              >
                {DAYS.map((days) => (
                  <option key={days} value={days}>
                    {days === 1 ? "Last 24 hours" : `Last ${days} days`}
                  </option>
                ))}
              </Select>
            )}
          </Field>
        </div>
        <fieldset className="@min-[44rem]:col-span-2">
          <legend className="mb-1.5">
            Workplace <span className="text-muted">(optional)</span>
          </legend>
          <Workplace wanted={wanted} change={(part) => setWanted({ ...wanted, ...part })} row />
        </fieldset>
      </div>
      {trouble && (
        <div role="alert" className="sr-only">
          <FieldError>{trouble}</FieldError>
        </div>
      )}
      <div className="mt-5">
        <Button type="submit" look={isTouched ? "main" : "plain"} busy={busy}>
          Save
        </Button>
      </div>
    </form>
  );
}
