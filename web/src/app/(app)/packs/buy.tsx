"use client";

import { useState } from "react";
import type { Pack, PurchaseInput } from "@/contract/schema";
import { startPurchase } from "@/site/actions/account";
import { dollars, plural } from "@/site/words";
import { Button } from "@/ui/button";
import { FieldError, Radio } from "@/ui/field";
import { useAct } from "@/ui/use-act";

export function Buy({ packs }: { packs: Pack[] }) {
  const { busy, run } = useAct();
  const [size, setSize] = useState(packs[1]?.applications ?? packs[0]?.applications);
  const [leaving, setLeaving] = useState(false);
  const [trouble, setTrouble] = useState<string | null>(null);
  const chosen = packs.find((pack) => pack.applications === size);
  const buy = async () => {
    if (!chosen) return;
    setTrouble(null);
    const applications = chosen.applications as PurchaseInput["applications"];
    const answer = await run(() => startPurchase({ applications }));
    if (!answer.ok) return setTrouble(answer.message);
    // Stays pressed while the browser goes to the checkout.
    setLeaving(true);
    window.location.assign(answer.value.checkoutUrl);
  };
  return (
    <div className="@container max-w-[68ch]">
      <fieldset className="grid gap-2 @min-[40rem]:grid-cols-3">
        <legend className="sr-only">Pack</legend>
        {packs.map(({ applications, amountCents }) => (
          // biome-ignore lint/a11y/noLabelWithoutControl: the dot inside is the control
          <label
            key={applications}
            className="flex items-center gap-4 rounded border border-rule px-4 py-3 hover:border-edge has-checked:border-ink @min-[40rem]:py-5"
          >
            <span className="flex">
              <Radio name="pack" checked={applications === size} onChange={() => setSize(applications)} />
            </span>
            <span className="flex flex-1 flex-wrap items-baseline justify-between gap-x-3 gap-y-1.5 @min-[40rem]:block">
              <span className="display text-d2">{dollars(amountCents)}</span>
              <span className="nums block @min-[40rem]:mt-1">{plural(applications, "application")}</span>
            </span>
          </label>
        ))}
      </fieldset>
      <Button look="main" size="lg" onClick={buy} busy={busy || leaving} className="mt-4 min-w-52 max-sm:w-full">
        {chosen ? `Pay ${dollars(chosen.amountCents)}` : "Pay"}
      </Button>
      {trouble && (
        <div role="alert" className="mt-2 max-w-md">
          <FieldError>{trouble}</FieldError>
        </div>
      )}
    </div>
  );
}
