import type { ReactNode } from "react";

/** Rows of facts. Give each `<tr>` its cells; the last column sits on the right. */
export function Table({ label, head, children }: { label: string; head: string[]; children: ReactNode }) {
  return (
    <div className="overflow-x-auto">
      <table className="nums w-full border-collapse text-left [&_td]:py-3 [&_td]:pr-6 [&_td]:align-baseline [&_td:last-child]:pr-0 [&_td:last-child]:text-right [&_tbody_tr]:border-rule [&_tbody_tr]:border-t">
        <caption className="sr-only">{label}</caption>
        <thead className="text-muted text-sm">
          <tr>
            {head.map((name) => (
              <th key={name} scope="col" className="pr-6 pb-2 last:pr-0 last:text-right">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}
