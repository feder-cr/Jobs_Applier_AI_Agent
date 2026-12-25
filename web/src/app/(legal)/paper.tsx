import type { ReactNode } from "react";
import { SUPPORT_EMAIL } from "@/site/config";
import { Page, Part, Top } from "@/ui/heading";

/** A page to be read once and calmly. `date` is the day it last changed. */
export function Paper({ title, date, children }: { title: string; date: string; children: ReactNode }) {
  const day = new Date(date).toLocaleDateString("en-US", { dateStyle: "long", timeZone: "UTC" });
  return (
    <Page className="w-full grow">
      <Top title={title}>
        <p className="text-muted">
          As of <time dateTime={date}>{day}</time>
        </p>
      </Top>
      {children}
    </Page>
  );
}

export function Says({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Part title={title}>
      <div className="grid max-w-[66ch] gap-3">{children}</div>
    </Part>
  );
}

/** Lines that begin with what they are about. */
export function Lines({ lines }: { lines: [about: string, words: ReactNode][] }) {
  return (
    <ul className="grid gap-2">
      {lines.map(([about, words]) => (
        <li key={about} className="text-muted">
          <b>{about}</b> {words}
        </li>
      ))}
    </ul>
  );
}

export const Write = () => (
  <a href={`mailto:${SUPPORT_EMAIL}`} className="link">
    {SUPPORT_EMAIL}
  </a>
);
