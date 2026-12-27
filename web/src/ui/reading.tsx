"use client";

import { useRouter } from "next/navigation";
import { createContext, Fragment, type ReactNode, useContext, useEffect, useMemo, useRef, useState } from "react";
import { allSaved, isSaving } from "@/site/saver";

const shown = new Set<string>();

const Again = createContext({
  /** Other pages show what was just changed here, so all are read again. This one stays as it is under the hands of the person. */
  tellOthers: () => {},
  /** The same, once this page is left: for what is saved with every pause in the writing. */
  tellOnLeaving: () => {},
});
export const useReading = () => useContext(Again);

/**
 * Around a page that a person writes on. `readId` names one reading of it, and a new reading draws it anew.
 *
 * A page seen a moment ago is shown again as it was when it was left, and what was saved meanwhile would be written
 * over. So one that is seen a second time, or was read while something was still being saved, is read again.
 */
export function Reading({ readId, children }: { readId: string; children: ReactNode }) {
  const router = useRouter();
  const [isOld] = useState(() => shown.has(readId));
  const [drawn, setDrawn] = useState({ readId, key: readId });
  const isQuiet = useRef(false);
  const onLeaving = useRef(false);
  if (drawn.readId !== readId) setDrawn({ readId, key: isQuiet.current ? drawn.key : readId });
  useEffect(() => {
    let gone = false;
    if (isOld || isSaving()) allSaved().then(() => !gone && router.refresh());
    return () => {
      gone = true;
    };
  }, [isOld, router]);
  useEffect(() => {
    isQuiet.current = false;
    return () => {
      shown.add(readId);
    };
  }, [readId]);
  useEffect(
    () => () => {
      if (onLeaving.current) allSaved().then(() => router.refresh());
    },
    [router],
  );
  const again = useMemo(
    () => ({
      tellOthers: () => {
        isQuiet.current = true;
        router.refresh();
      },
      tellOnLeaving: () => {
        onLeaving.current = true;
      },
    }),
    [router],
  );
  return (
    <Again value={again}>
      <Fragment key={drawn.key}>{children}</Fragment>
    </Again>
  );
}
