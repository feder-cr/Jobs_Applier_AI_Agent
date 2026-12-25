"use client";

import { Button } from "@/ui/button";
import { Page, Top } from "@/ui/heading";

export default function ErrorPage({ retry }: { error: unknown; retry: () => void }) {
  return (
    <Page>
      <div role="alert">
        <Top title="This page did not open" />
        <p className="max-w-[60ch]">
          Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait a
          minute.
        </p>
      </div>
      <div className="mt-5 flex flex-wrap items-center gap-x-5 gap-y-3">
        <Button look="main" onClick={retry}>
          Try again
        </Button>
        {/* Not a link inside the app, because what failed may be what makes those work. */}
        <a href="/" className="link">
          Start page
        </a>
      </div>
    </Page>
  );
}
