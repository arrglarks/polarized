// A signature's kind: its scan group and group taken together (#350), as
// its row's icon shows it and the kind picker offers it.

import type { ScanGroup, SignatureGroup } from "./bindings";

export type KindName = SignatureGroup | "Combat anomaly" | "Ore anomaly" | "Anomaly";

export interface SignatureKind {
  name: KindName;
  /** What picking it writes. */
  scanGroup: ScanGroup;
  group: SignatureGroup;
}

/** Nothing known yet: what the Add form starts at. */
export const UNKNOWN: SignatureKind = {
  name: "Unknown",
  scanGroup: "Signature",
  group: "Unknown",
};

const ANOMALY: SignatureKind = { name: "Anomaly", scanGroup: "Anomaly", group: "Unknown" };

/** Every kind, in the picker's order. */
export const KINDS: readonly SignatureKind[] = [
  UNKNOWN,
  { name: "Wormhole", scanGroup: "Signature", group: "Wormhole" },
  { name: "Data", scanGroup: "Signature", group: "Data" },
  { name: "Relic", scanGroup: "Signature", group: "Relic" },
  { name: "Gas", scanGroup: "Signature", group: "Gas" },
  { name: "Combat", scanGroup: "Signature", group: "Combat" },
  { name: "Ore", scanGroup: "Signature", group: "Ore" },
  { name: "Combat anomaly", scanGroup: "Anomaly", group: "Combat" },
  { name: "Ore anomaly", scanGroup: "Anomaly", group: "Ore" },
  ANOMALY,
];

/** The kind a stored scan group and group show as. A pair that isn't
 * offered, such as a gas anomaly, shows as plain Anomaly. */
export function kindOf(scanGroup: ScanGroup, group: SignatureGroup): SignatureKind {
  return KINDS.find((k) => k.scanGroup === scanGroup && k.group === group) ?? ANOMALY;
}
