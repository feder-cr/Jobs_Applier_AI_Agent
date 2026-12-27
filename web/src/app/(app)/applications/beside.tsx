"use client";

import { usePathname } from "next/navigation";
import {
  createContext,
  type ReactNode,
  type RefObject,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
} from "react";
import type { Application } from "@/contract/schema";
import { cx } from "@/ui/cx";

type Told = Pick<Application, "applicationId" | "updatedAt">;
const nameOf = ({ applicationId, updatedAt }: Told) => `${applicationId} ${updatedAt}`;

/** One that was sent from its form. `sure` once the answer came, and `since` is when the server moved it last before. */
interface Going {
  sure: boolean;
  since: string;
}
const NONE: ReadonlyMap<string, Going> = new Map();
/** What the open form knows before the server says it to the list. */
const Known = createContext<{
  toGo: ReadonlyMap<string, number>;
  tell: (name: string, count: number | null) => void;
  going: ReadonlyMap<string, Going>;
  tellGoing: (app: Told, sure: boolean | null) => void;
  /** Which row the list went to last. */
  shown: RefObject<string | null>;
}>({ toGo: new Map(), tell: () => {}, going: NONE, tellGoing: () => {}, shown: { current: null } });

/** The list and, beside it, what is open. A phone has one or the other. */
export function Beside({ list, children }: { list: ReactNode; children: ReactNode }) {
  const isOpen = usePathname() !== "/applications";
  const [toGo, setToGo] = useState<ReadonlyMap<string, number>>(new Map());
  const [going, setGoing] = useState(NONE);
  const shown = useRef<string | null>(null);
  const tell = useCallback(
    (name: string, count: number | null) =>
      setToGo((had) => {
        if ((had.get(name) ?? null) === count) return had;
        const next = new Map(had);
        if (count === null) next.delete(name);
        else next.set(name, count);
        return next;
      }),
    [],
  );
  const tellGoing = useCallback(
    ({ applicationId, updatedAt }: Told, sure: boolean | null) =>
      setGoing((had) => {
        const next = new Map(had);
        if (sure === null) next.delete(applicationId);
        else next.set(applicationId, { sure, since: updatedAt });
        return next;
      }),
    [],
  );
  return (
    <Known value={{ toGo, tell, going, tellGoing, shown }}>
      <div className={cx("contents", isOpen && "max-lg:hidden")}>{list}</div>
      <div
        className={cx(
          "empty:hidden lg:h-full lg:min-w-0 lg:flex-1",
          // Out of sight on a phone, and not gone: Next.js goes to the top of a page where it finds something of it.
          !isOpen && "max-lg:invisible max-lg:absolute max-lg:top-0 max-lg:size-px max-lg:overflow-hidden",
        )}
      >
        {children}
      </div>
    </Known>
  );
}

/**
 * How many answers are still to go. The server counts those the company left open, and not what was answered since, so
 * the open form tells the list. A form that has changed after that is counted anew.
 */
export function useToGo(app: Application): number {
  return useContext(Known).toGo.get(nameOf(app)) ?? app.questionCount;
}

/** `kept` when what was answered is still there after the person has left. */
export function useTellToGo(app: Told, count: number | null, kept: boolean) {
  const { tell } = useContext(Known);
  const name = nameOf(app);
  useEffect(() => tell(name, count), [tell, name, count]);
  useEffect(() => {
    if (!kept) return () => tell(name, null);
  }, [tell, name, kept]);
}

/** Brings the row that is opened into sight. One that is open and moves to another group does not take the list along. */
export function useInSight(row: RefObject<HTMLElement | null>, applicationId: string, isOpen: boolean) {
  const { shown } = useContext(Known);
  useEffect(() => {
    if (!isOpen || shown.current === applicationId) return;
    shown.current = applicationId;
    row.current?.scrollIntoView({ block: "nearest" });
  }, [row, shown, applicationId, isOpen]);
}

/** What the open form does with it: `false` while nobody knows whether it went, and null when it did not. */
export const useTellGoing = () => useContext(Known).tellGoing;

/**
 * An application as this tab knows it. One on the way does not say whether its form is still being filled in or was
 * approved, and one approved here is known to be going out. `isChecked` while nobody knows whether it went.
 */
export function useAsKnown(app: Application): { app: Application; isChecked: boolean } {
  const going = useContext(Known).going.get(app.applicationId);
  // The server has not moved it since, so its word is the older one.
  const isBehind = app.status === "needs_review" && going?.since === app.updatedAt;
  const isOut = going?.sure && (isBehind || app.status === "sending");
  return {
    app: isOut ? { ...app, status: "sending", review: false } : app,
    isChecked: isBehind && !going.sure,
  };
}
