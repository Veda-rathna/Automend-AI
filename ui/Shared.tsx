import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";
import { api, type Prices } from "./api";

export type Guard = (work: Promise<unknown>) => Promise<void>;
export const rupees = (n: number) => `₹${n.toLocaleString("en-IN")}`;

export function Fold({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className="fold">
      <summary>{title}<ChevronRight /></summary>
      <div className="inside">{children}</div>
    </details>
  );
}

export function Sources({ prices, guard }: { prices: Prices; guard: Guard }) {
  return (
    <Fold title="Where these prices come from">
      <ul>
        {prices.sources.map((s) => (
          <li key={s.url}><button className="link" onClick={() => guard(api.openPage(s.url))}>{s.name}</button>, {s.date}: {rupees(s.low)}{s.high > s.low && ` to ${rupees(s.high)}`}</li>
        ))}
      </ul>
    </Fold>
  );
}
