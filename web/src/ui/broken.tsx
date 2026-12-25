"use client";

import { Alone } from "./alone";
import { Button } from "./button";
import { HawkHears } from "./mascot";

/**
 * What stands in for a page that could not be made, when the frame of the app is gone too. The reason is in the server's
 * log and not for a person to decode.
 */
export function Broken({ retry }: { retry: () => void }) {
  return (
    <>
      <HawkHears news="failed" />
      <Alone
        alert
        title="This page did not open"
        intro={
          <p>
            Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait a
            minute.
          </p>
        }
      >
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
          <Button look="main" size="lg" onClick={retry}>
            Try again
          </Button>
          {/* Not a link inside the app, because what failed may be what makes those work. */}
          <a href="/" className="link">
            Start page
          </a>
        </div>
      </Alone>
    </>
  );
}
