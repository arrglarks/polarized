// The sections the System panel sorts a system's signatures into (#360): its
// wormholes, whatever their signatures' kinds (spec #585 W3), and the others
// by signature kind.

import type { SignatureLine } from "./bindings";
import type { ListedWormhole } from "./systemWormholes";

export type SectionName = "Unknown" | "Wormholes" | "Other Signatures" | "Anomalies";

/** A row of the panel's list, in its section: a wormhole's, or another
 * signature's. */
export type ListedRow = {
  /** The same while its signature moves between sections, so the row moves
   * too instead of being made anew. */
  key: string;
  section: SectionName;
  /** How many rows its section has, on the section's first row; else `null`. */
  count: number | null;
} & ({ wormhole: ListedWormhole; sig: null } | { wormhole: null; sig: SignatureLine });

function sectionOf({ scan_group, group }: SignatureLine): SectionName {
  if (scan_group === "Anomaly") return "Anomalies";
  return group === "Unknown" ? "Unknown" : "Other Signatures";
}

/** Every row in section order: `wormholes` in theirs, and those of
 * `signatures` that aren't one of them in the others. Each keeps its order,
 * and a section with none has no row. */
export function inSections(
  signatures: readonly SignatureLine[],
  wormholes: readonly ListedWormhole[],
): ListedRow[] {
  const holes = new Set(wormholes.map((w) => w.sigId));
  const others = signatures.filter((s) => !holes.has(s.sig_id));
  const of = (section: SectionName): ListedRow[] =>
    others
      .filter((s) => sectionOf(s) === section)
      .map((sig, i, all) => ({
        key: sig.sig_id,
        section,
        count: i === 0 ? all.length : null,
        wormhole: null,
        sig,
      }));
  return [
    ...of("Unknown"),
    ...wormholes.map((wormhole, i): ListedRow => ({
      key: wormhole.key,
      section: "Wormholes",
      count: i === 0 ? wormholes.length : null,
      wormhole,
      sig: null,
    })),
    ...of("Other Signatures"),
    ...of("Anomalies"),
  ];
}
