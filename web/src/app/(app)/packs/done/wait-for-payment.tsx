"use client";

import { useEffect, useState } from "react";
import { ButtonLink } from "@/ui/button";
import { Live } from "@/ui/live";
import { Message } from "@/ui/message";
import { Mark } from "@/ui/status";

const LONG = 90_000;

/** The payment is confirmed by the bank and not by coming back here, which can take a moment. */
export function WaitForPayment({ since }: { since: string }) {
  const [late, setLate] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setLate(true), LONG);
    return () => clearTimeout(timer);
  }, []);
  return (
    <>
      <Live version={since} moving />
      {late ? (
        <Message title="Not confirmed yet" action={<ButtonLink href="/packs">Your packs</ButtonLink>}>
          If you paid, the applications are added as soon as the payment is confirmed. You do not need to wait here, and
          you do not need to pay again. If you left the checkout, nothing was charged.
        </Message>
      ) : (
        <Message title="Waiting for the payment">
          <p className="flex items-center gap-3">
            <Mark tone="working" /> This takes a few seconds, sometimes a minute.
          </p>
        </Message>
      )}
    </>
  );
}
