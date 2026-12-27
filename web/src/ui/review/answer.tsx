"use client";

import { type ComponentProps, useState } from "react";
import type { ReviewField } from "@/contract/schema";
import { controlFor, type Value } from "@/site/review-form";
import { Checkbox, Radio, Select, TextArea, TextInput, Tick } from "../field";

const TYPES = { email: "email", phone: "tel", link: "url", line: "text" } as const;

/** The control for one question of the company's form. */
export function AnswerControl({
  field,
  value,
  onChange,
  labelId,
  describedBy,
  invalid,
}: {
  field: Pick<ReviewField, "fieldId" | "kind" | "options" | "required">;
  value: Value;
  onChange: (value: Value) => void;
  labelId: string;
  describedBy?: string;
  invalid?: boolean;
}) {
  const [filter, setFilter] = useState("");
  const control = controlFor(field);
  const options = field.options ?? [];
  const text = Array.isArray(value) ? (value[0] ?? "") : value === null ? "" : String(value);
  const tied = { "aria-labelledby": labelId, "aria-describedby": describedBy, "aria-invalid": invalid || undefined };
  // Emptying a box means leaving the question empty, which the form knows as null.
  const write = (typed: string) => onChange(typed === "" ? null : typed);

  switch (control) {
    case "text":
      return <TextArea {...tied} value={text} maxLength={10_000} onChange={(event) => write(event.target.value)} />;
    case "date":
      return (
        <TextInput
          {...tied}
          // A date the company wrote its own way stays as it wrote it.
          type={text === "" || /^\d{4}-\d{2}-\d{2}$/.test(text) ? "date" : "text"}
          value={text}
          onChange={(event) => write(event.target.value)}
          className="max-w-48"
        />
      );
    case "yes_no":
    case "one": {
      const choices =
        control === "one"
          ? options.map(({ label, value: code }) => ({ label, code, on: text === code, to: code as Value }))
          : [true, false].map((yes) => ({
              label: yes ? "Yes" : "No",
              code: `${yes}`,
              on: value === yes,
              to: yes as Value,
            }));
      return (
        <div role="radiogroup" {...tied} className="flex flex-wrap gap-2.5">
          {choices.map(({ label, code, on, to }) => (
            <Choice key={code} type="radio" name={field.fieldId} checked={on} onChange={() => onChange(to)}>
              {label}
            </Choice>
          ))}
        </div>
      );
    }
    case "list":
      return (
        <Select {...tied} value={text} onChange={(event) => write(event.target.value)} className="max-w-sm">
          <option value="" disabled={field.required}>
            {field.required ? "Choose one" : "No answer"}
          </option>
          {options.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </Select>
      );
    case "many": {
      const chosen = Array.isArray(value) ? value : [];
      const isLong = options.length > 10;
      const listed = options.filter(({ label }) => label.toLowerCase().includes(filter.toLowerCase()));
      const Box = isLong ? Tick : Choice;
      const boxes = listed.map((option) => (
        <Box
          key={option.value}
          checked={chosen.includes(option.value)}
          onChange={(event) =>
            // Kept in the order of the form, whatever the order they were ticked in.
            onChange(
              options
                .map((one) => one.value)
                .filter((one) => (one === option.value ? event.target.checked : chosen.includes(one))),
            )
          }
        >
          {option.label}
        </Box>
      ));
      return (
        <fieldset aria-labelledby={labelId} aria-describedby={describedBy}>
          {isLong ? (
            <>
              <TextInput
                value={filter}
                onChange={(event) => setFilter(event.target.value)}
                placeholder={`Find in ${options.length} choices`}
                aria-label="Find a choice"
                className="mb-2.5 max-w-sm"
              />
              <div className="grid max-h-64 gap-x-6 overflow-y-auto rounded border border-edge bg-field px-3.5 py-2 sm:grid-cols-2">
                {boxes}
              </div>
            </>
          ) : (
            <div className="flex flex-wrap gap-2.5">{boxes}</div>
          )}
        </fieldset>
      );
    }
    case "email":
    case "phone":
    case "link":
    case "line":
      return (
        <TextInput
          {...tied}
          type={TYPES[control]}
          value={text}
          maxLength={10_000}
          onChange={(event) => write(event.target.value)}
        />
      );
    default:
      return null;
  }
}

/** One answer among a few, as a box that can be pressed anywhere. */
function Choice({ type, children, ...input }: ComponentProps<"input"> & { type?: "radio" }) {
  const Box = type === "radio" ? Radio : Checkbox;
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the box inside is the control
    <label className="flex min-h-11 items-center gap-3 rounded border border-rule bg-field py-2 pr-4 pl-3 hover:border-edge has-checked:border-ink has-focus-visible:outline-2 has-focus-visible:outline-wait has-focus-visible:outline-offset-2 [&_input]:outline-none">
      <span className="flex">
        <Box {...input} />
      </span>
      <span className="min-w-0">{children}</span>
    </label>
  );
}
