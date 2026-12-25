"use client";

import { useRouter } from "next/navigation";
import { type FormEvent, useRef, useState } from "react";
import type { Details } from "@/contract/schema";
import { saveProfile } from "@/site/actions/profile";
import type { Country } from "@/site/countries";
import { mistakesIn, PERMITS, type Permit, permitOf, tidy } from "@/site/details";
import { Button } from "../button";
import { cx } from "../cx";
import { Field, FieldError, Select, TextInput } from "../field";
import { Drawn } from "../signs";
import { useSay } from "../toast";
import { useAct } from "../use-act";

type Text = Exclude<keyof Details, "workAuthorizations">;
interface Line {
  name: Text;
  label: string;
  type?: "email" | "tel" | "url";
  auto?: string;
  optional?: boolean;
  placeholder?: string;
  hint?: string;
  /** Short enough to share a line on a phone. */
  half?: boolean;
}

const PERSON: Line[] = [
  { name: "firstName", label: "First name", auto: "given-name", half: true },
  { name: "lastName", label: "Last name", auto: "family-name", half: true },
  {
    name: "email",
    label: "Email",
    type: "email",
    auto: "email",
    hint: "Forms get your AIHawk address instead, so that you read the answers here.",
  },
  { name: "phone", label: "Phone, with country code", type: "tel", auto: "tel", placeholder: "+1 555 0100" },
];
const POSTAL: Line = { name: "postalCode", label: "ZIP or postal code", auto: "postal-code", half: true };
const PLACE: Line[] = [
  { name: "city", label: "City", auto: "address-level2", optional: true, half: true },
  { name: "state", label: "State or region", auto: "address-level1", optional: true },
];
const LINKS: Line[] = [
  { name: "linkedin", label: "LinkedIn", type: "url", optional: true, placeholder: "linkedin.com/in/your-name" },
  { name: "github", label: "GitHub", type: "url", optional: true, placeholder: "github.com/your-name" },
  { name: "website", label: "Website", type: "url", optional: true },
];

/** Two columns, or three where there is room. In a narrow place only what is short shares a line. */
const GRID = "grid grid-cols-2 gap-x-4 gap-y-4 @min-[44rem]:grid-cols-3";
const WHOLE = "@max-[32rem]:col-span-2";

/** What every company's form asks. It is typed once, here. */
export function DetailsForm({
  details: first,
  countries,
  submit = "Save",
  onSaved,
}: {
  details: Details;
  countries: Country[];
  submit?: string;
  onSaved?: () => void;
}) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const form = useRef<HTMLFormElement>(null);
  const [details, setDetails] = useState(first);
  const [mistakes, setMistakes] = useState<Record<string, string>>({});
  const [trouble, setTrouble] = useState<string | null>(null);
  /** Someone who sets up sees what has to be there, and the rest when they ask for it. */
  const isStart = onSaved !== undefined;
  const isTouched = JSON.stringify(details) !== JSON.stringify(first);
  const set = (change: Partial<Details>) => setDetails((had) => ({ ...had, ...change }));

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setTrouble(null);
    setMistakes({});
    const kept = tidy(details);
    const answer = await run(() => saveProfile({ details: kept }));
    if (!answer.ok) {
      const found = mistakesIn(answer.extra);
      setMistakes(found);
      setTrouble(answer.message);
      const name = Object.keys(found)[0];
      const field = name && form.current?.querySelector<HTMLElement>(`[name="${name}"]`);
      if (field) {
        field.closest("details")?.setAttribute("open", "");
        field.focus();
      }
      return;
    }
    setDetails(answer.value.details);
    say("Details saved.");
    onSaved?.();
    router.refresh();
  };

  const line = ({ name, label, type, auto, optional, placeholder, hint, half }: Line) => {
    // Nobody but the person can fill it in: their resume does not say it. It is empty, and has a brown line round it.
    const waits = !optional && !details[name];
    return (
      <Field
        key={name}
        className={half ? undefined : WHOLE}
        label={label}
        optional={optional}
        hint={hint}
        error={mistakes[name]}
      >
        {(control) => (
          <TextInput
            {...control}
            name={name}
            className={waits ? "not-aria-invalid:border-wait" : undefined}
            // Not type=url: it refuses "linkedin.com/in/ada", which is how people write it.
            type={type === "url" ? "text" : type}
            inputMode={type === "url" ? "url" : undefined}
            autoCapitalize={type ? "none" : undefined}
            autoComplete={auto ?? "off"}
            required={!optional}
            maxLength={200}
            placeholder={placeholder}
            value={details[name] ?? ""}
            onChange={(event) => set({ [name]: event.target.value })}
          />
        )}
      </Field>
    );
  };
  const postalCodes = countries.find(({ code }) => code === details.country)?.postalCodes ?? true;
  return (
    <form ref={form} onSubmit={save} className="@container grid gap-5">
      <div className={GRID}>
        {PERSON.map(line)}
        <Field label="Country you live in" error={mistakes.country} className={WHOLE}>
          {(control) => (
            <Select
              {...control}
              name="country"
              autoComplete="country"
              value={details.country}
              onChange={(event) => set({ country: event.target.value })}
            >
              <CountryOptions countries={countries} />
            </Select>
          )}
        </Field>
        {line({ ...POSTAL, optional: !postalCodes })}
        {!isStart && [...PLACE, ...LINKS].map(line)}
      </div>
      {isStart && (
        <details className="group">
          <summary className="link flex w-fit list-none items-center gap-2 pointer-coarse:min-h-11 [&::-webkit-details-marker]:hidden">
            City, state and links (optional)
            <Drawn sign="down" className="size-4 group-open:rotate-180" />
          </summary>
          <div className={cx(GRID, "pt-4")}>{[...PLACE, ...LINKS].map(line)}</div>
        </details>
      )}
      <Permits
        value={details.workAuthorizations}
        home={details.country}
        countries={countries}
        error={mistakes.workAuthorizations}
        onChange={(workAuthorizations) => set({ workAuthorizations })}
      />
      {trouble && (
        <div role="alert">
          <FieldError>{trouble}</FieldError>
        </div>
      )}
      <div>
        {/* Where it only saves, it is loud once there is something to save. */}
        <Button type="submit" look={isStart || isTouched ? "main" : "plain"} busy={busy}>
          {submit}
        </Button>
      </div>
    </form>
  );
}

function CountryOptions({ countries }: { countries: Country[] }) {
  return countries.map(({ code, name }) => (
    <option key={code} value={code}>
      {name}
    </option>
  ));
}

function Permits({
  value,
  home,
  countries,
  error,
  onChange,
}: {
  value: Details["workAuthorizations"];
  home: string;
  countries: Country[];
  error?: string;
  onChange: (value: Details["workAuthorizations"]) => void;
}) {
  const free = countries.filter(({ code }) => !value.some((one) => one.country === code));
  const change = (at: number, made: Partial<Details["workAuthorizations"][number]>) =>
    onChange(value.map((one, index) => (index === at ? { ...one, ...made } : one)));
  const add = () => {
    const country = free.find(({ code }) => code === home) ?? free[0];
    if (country) onChange([...value, { country: country.code, authorized: true, needsSponsorship: false }]);
  };
  return (
    <fieldset>
      <legend>Where you may work</legend>
      <p className="mt-0.5 text-muted text-sm leading-snug">
        Almost every form asks this. AIHawk answers it with what you say here, and asks you about any other country.
      </p>
      <ul className="mt-2.5 grid max-w-3xl gap-x-2 gap-y-4 empty:hidden sm:gap-y-2">
        {value.map((one, at) => (
          <li key={one.country} className="flex flex-wrap items-center gap-2 sm:flex-nowrap">
            <Select
              aria-label="Country"
              value={one.country}
              onChange={(event) => change(at, { country: event.target.value })}
              className="w-full sm:w-52"
            >
              <CountryOptions
                countries={countries.filter((country) => country.code === one.country || free.includes(country))}
              />
            </Select>
            <Select
              aria-label="Your permission to work there"
              value={permitOf(one)}
              onChange={(event) => {
                const permit = PERMITS.find(({ key }) => key === (event.target.value as Permit)) ?? PERMITS[0];
                change(at, { authorized: permit.authorized, needsSponsorship: permit.needsSponsorship });
              }}
              className="min-w-0 flex-1"
            >
              {PERMITS.map(({ key, words }) => (
                <option key={key} value={key}>
                  {words}
                </option>
              ))}
            </Select>
            <Button look="quiet" onClick={() => onChange(value.filter((_, index) => index !== at))}>
              Remove
            </Button>
          </li>
        ))}
      </ul>
      {error && <FieldError>{error}</FieldError>}
      <Button size="sm" onClick={add} className="mt-3" disabled={free.length === 0 || value.length >= 20}>
        Add a country
      </Button>
    </fieldset>
  );
}
