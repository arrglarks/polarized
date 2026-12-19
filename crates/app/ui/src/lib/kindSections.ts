// The sections the System panel sorts a system's signatures into (#360), by
// signature kind.

import type { SignatureLine } from "./bindings";

type Kinded = Pick<SignatureLine, "scan_group" | "group">;

export type SectionName = "Unknown" | "Wormholes" | "Other Signatures" | "Anomalies";

/** Every section, in the panel's order. */
const SECTIONS: readonly SectionName[] = ["Unknown", "Wormholes", "Other Signatures", "Anomalies"];

function sectionOf({ scan_group, group }: Kinded): SectionName {
  if (scan_group === "Anomaly") return "Anomalies";
  if (group === "Unknown") return "Unknown";
  return group === "Wormhole" ? "Wormholes" : "Other Signatures";
}

/** `signatures` in their sections, each keeping their order; a section with
 * none is left out. */
export function inSections<S extends Kinded>(
  signatures: readonly S[],
): { name: SectionName; signatures: S[] }[] {
  return SECTIONS.map((name) => ({
    name,
    signatures: signatures.filter((s) => sectionOf(s) === name),
  })).filter((section) => section.signatures.length > 0);
}
