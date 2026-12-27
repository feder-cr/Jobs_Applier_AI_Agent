"use client";

import Form from "next/form";
import { useRef } from "react";
import { giveEmail } from "@/app/sign-in/given";
import { Button } from "../button";
import { TextInput } from "../field";

/**
 * Takes the address on to the page that asks for the code. The field has no `name`, so that the address stays out of the
 * address bar: without JavaScript that page simply asks for it.
 */
export function Email() {
  const email = useRef<HTMLInputElement>(null);
  return (
    <Form
      action="/sign-in"
      onSubmit={() => giveEmail(email.current?.value ?? "")}
      className="mt-6 flex flex-wrap gap-2.5"
    >
      <TextInput
        ref={email}
        type="email"
        aria-label="Email"
        autoComplete="email"
        placeholder="you@example.com"
        className="h-12! min-w-0 flex-[1_1_13.5rem] px-4! text-[1.125rem]!"
      />
      <Button type="submit" look="main" size="lg" className="flex-[1_0_auto] px-5!">
        Start with your email
      </Button>
    </Form>
  );
}
