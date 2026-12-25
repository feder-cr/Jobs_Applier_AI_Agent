"use client";

import { useEffect } from "react";
import { Button } from "@/ui/button";
import { cx } from "@/ui/cx";
import { tellHawk } from "@/ui/mascot";
import { SIDES } from "./frame";
import { Head, Pane } from "./pane";

/** One application that did not open. The list beside it stays. */
export default function ErrorPage({ retry }: { error: unknown; retry: () => void }) {
  useEffect(() => tellHawk("failed"), []);
  return (
    <Pane label="Application">
      <div role="alert">
        <Head title="This did not open" />
        <p className={cx(SIDES, "max-w-[60ch]")}>
          Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait a
          minute.
        </p>
      </div>
      <div className={cx(SIDES, "pt-5 pb-10")}>
        <Button look="main" onClick={retry}>
          Try again
        </Button>
      </div>
    </Pane>
  );
}
