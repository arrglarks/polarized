// What the System panel lists, and in which order (#798): a system's
// signatures with its wormholes among them, and its anomalies as a group of
// their own. The user sorts each group by a column (`sortOrder.svelte.ts`).

import type { SignatureLine } from "./bindings";
import { claimantsText } from "./conflict";
import { kindOf, type KindName } from "./signatureKind";
import type { Column, Order } from "./sortOrder.svelte";
import type { ListedWormhole } from "./systemWormholes";

/** A row of the panel's list: a wormhole's, or another signature's. */
export type TableRow = {
  /** The same whatever its kind and wherever it is, so the row moves instead
   * of being made anew. */
  key: string;
} & ({ wormhole: ListedWormhole; sig: null } | { wormhole: null; sig: SignatureLine });

export interface SignatureTable {
  /** The signatures, and every wormhole of the system: also one with no
   * signature here, or whose signature is of another kind (spec #585 W2, W3). */
  signatures: TableRow[];
  anomalies: TableRow[];
}

/** The rows for `wormholes`, and for those of `signatures` that aren't one of
 * them, each group in its order. */
export function signatureTable(
  signatures: readonly SignatureLine[],
  wormholes: readonly ListedWormhole[],
  order: { signatures: Order; anomalies: Order },
): SignatureTable {
  const holes = new Set(wormholes.map((w) => w.sigId));
  const others = signatures.filter((s) => !holes.has(s.sig_id));
  const rows = (of: SignatureLine[]) =>
    of.map((sig): TableRow => ({ key: sig.sig_id, wormhole: null, sig }));
  const anomaly = (s: SignatureLine) => s.scan_group === "Anomaly";
  return {
    signatures: sorted(
      [
        ...wormholes.map((wormhole): TableRow => ({ key: wormhole.key, wormhole, sig: null })),
        ...rows(others.filter((s) => !anomaly(s))),
      ],
      order.signatures,
    ),
    anomalies: sorted(rows(others.filter(anomaly)), order.anomalies),
  };
}

/** What a row is sorted by in each column; `null` for nothing to sort by. */
const VALUE: Record<Column, (row: TableRow) => string | null> = {
  kind: ({ wormhole, sig }): KindName =>
    wormhole ? "Wormhole" : kindOf(sig.scan_group, sig.group).name,
  id: ({ wormhole, sig }) => (wormhole ? wormhole.sigId : sig.sig_id),
  name: ({ wormhole, sig }) => (wormhole ? leadsTo(wormhole) : sig.name) || null,
};

/** Where its row says the wormhole leads, if that is known. */
function leadsTo({ onMap, far }: ListedWormhole): string | null {
  return onMap.kind === "conflict" ? claimantsText(onMap.claimants) : (far?.name ?? null);
}

/** `rows` by `column`, and where that is the same by sig ID, A to Z. A row
 * without the value goes last in both directions. */
function sorted(rows: TableRow[], { column, descending }: Order): TableRow[] {
  return rows.sort(
    (a, b) => compare(VALUE[column](a), VALUE[column](b), descending) || compare(VALUE.id(a), VALUE.id(b)),
  );
}

function compare(a: string | null, b: string | null, descending = false): number {
  if (a === null || b === null) return Number(a === null) - Number(b === null);
  return descending ? b.localeCompare(a) : a.localeCompare(b);
}
