// The rows of the System panel's Wormholes section (spec #585, W2 to W5): one
// for each wormhole of a system, whether the map draws it as a connection or
// as an unknown system, and whether or not a signature is known for it there.
// Which signatures are wormholes, the rows' order, and what each row reads of
// the view, is worked out here and nowhere else. Rust works out the facts
// (ADR 0008); this only joins them.

import type {
  Claimant,
  ConnectionLine,
  FarSystem,
  MapView,
  SignatureLine,
  SystemCard,
  UnknownSystem,
  WormholeLine,
} from "./bindings";
import { claimedTooText, conflictText } from "./conflict";
import type { Outline } from "./flow";
import { kindOf } from "./signatureKind";
import type { Shown } from "./unknown";
import { NO_TYPE_FITS, overriddenText, shortState } from "./wormhole";

/** What the rows read of the map's view. */
export type WormholesView = Pick<MapView, "systems" | "connections" | "unknowns">;

/** A connection: `near` is its wormhole in this system, `far` the other. */
type ConnectionHole = {
  kind: "connection";
  line: ConnectionLine;
  near: WormholeLine;
  far: WormholeLine;
};

/** What the map has for a row's wormhole. */
export type Hole =
  | ConnectionHole
  | { kind: "unknown"; unknown: UnknownSystem }
  /** A conflicting claim: which connection's it is isn't settled (W23). */
  | { kind: "conflict"; claimants: Claimant[] }
  /** Only a removed connection claims its signature (ADR 0011), so the map
   * shows nothing for it. */
  | { kind: "removed" };

export interface WormholeRow {
  /** Which of the system's rows it is: its signature's ID here, or with no
   * signature its connection's. */
  key: string;
  /** Its sig ID on this side; `null` for a connection with none claimed. */
  sigId: string | null;
  /** Its signature on this side; `null` without one, and for one claimed but
   * no longer in the system. */
  sig: SignatureLine | null;
  hole: Hole;
  /** The hole type on this side, entered or else inferred. */
  holeType: Shown | null;
  /** The class it leads into. */
  class: Shown | null;
  /** The system it leads to, once known. */
  far: FarSystem | null;
  /** Its size, life and mass, for `shortState` and `connectionLabel`. */
  line: ConnectionLine | UnknownSystem | null;
  /** Why its facts can't all be true (W10), in the words the opened row's
   * fields use; empty when they can. */
  warnings: string[];
  /** The one of them about its signature's kind (W22). */
  kindWarning: string | null;
  /** What hovering or focusing the row outlines on the map (W12). */
  outline: Outline | null;
}

/** The rows of the wormholes in `card`'s system, in the order they show (W5):
 * open connections with no signature here, then rows with one by sig ID, then
 * collapsed connections with none. Rust sends connections in order of ID. */
export function systemWormholes(card: SystemCard, view: WormholesView): WormholeRow[] {
  const listed = new Set(card.signatures.map((s) => s.sig_id));
  const rows = card.signatures.flatMap((sig) => {
    const hole = holeOf(sig, card.id, view);
    return hole === null ? [] : [rowOf(sig.sig_id, sig, hole, view)];
  });
  for (const line of view.connections) {
    const hole = connectionIn(card.id, line);
    if (hole === null) continue;
    const sigId = hole.near.sig_id;
    if (sigId === null || !listed.has(sigId)) rows.push(rowOf(line.id, null, hole, view));
  }
  return rows.sort((a, b) => {
    if (a.sigId === null || b.sigId === null) return group(a) - group(b);
    return a.sigId < b.sigId ? -1 : a.sigId > b.sigId ? 1 : 0;
  });
}

/** What `row`'s wormhole still needs filling in at `now` (W9), as its dot
 * names it. Nothing for one that is gone, or whose claim conflicts; nor for
 * one that only a removed connection claims, as none of it can be filled in.
 * Apart from the rows, which don't change as time passes. */
export function missingFrom(row: WormholeRow, now: number): string[] {
  const { hole, line } = row;
  if (line === null) return [];
  const { life } = shortState(line, now);
  if (life === "expired" || life === "collapsed") return [];
  const missing: string[] = [];
  if (row.sigId === null) missing.push("signature");
  if (row.holeType === null) missing.push("type");
  if (row.far === null) missing.push("system");
  // Only while there is one to pick: most far systems are never scanned.
  if (hole.kind === "connection" && hole.far.sig_id === null && hole.far.claimable.length > 0) {
    missing.push("far signature");
  }
  if (line.size === null) missing.push("size");
  return missing;
}

function group({ sigId, hole }: WormholeRow): number {
  if (sigId !== null) return 1;
  return hole.kind === "connection" && hole.line.collapsed ? 2 : 0;
}

/** `line` as a wormhole of `system`, or `null` if neither end is there. */
function connectionIn(system: number, line: ConnectionLine): ConnectionHole | null {
  const [a, b] = [line.a_wormhole, line.b_wormhole];
  if (a.system === system) return { kind: "connection", line, near: a, far: b };
  return b.system === system ? { kind: "connection", line, near: b, far: a } : null;
}

/** The wormhole signature `sig` of `system` is, or `null` if it isn't one.
 * A claimed signature is, whatever its kind (W3). */
function holeOf(sig: SignatureLine, system: number, view: WormholesView): Hole | null {
  if (sig.conflict.length > 0) return { kind: "conflict", claimants: sig.conflict };
  for (const line of view.connections) {
    const hole = connectionIn(system, line);
    if (hole?.near.sig_id === sig.sig_id) return hole;
  }
  const unknown = view.unknowns.find((u) => u.system === system && u.sig_id === sig.sig_id);
  if (unknown) return { kind: "unknown", unknown };
  const wormhole = sig.scan_group === "Signature" && sig.group === "Wormhole";
  return wormhole ? { kind: "removed" } : null;
}

function rowOf(key: string, sig: SignatureLine | null, hole: Hole, view: WormholesView): WormholeRow {
  const claim = hole.kind === "connection" ? hole : null;
  const row: WormholeRow = {
    key,
    sigId: sig?.sig_id ?? claim?.near.sig_id ?? null,
    sig,
    hole,
    holeType: null,
    class: null,
    far: null,
    line: null,
    warnings: [],
    kindWarning: null,
    outline: null,
  };
  const claimed = sig?.far_end;
  if (claimed) row.outline = { connection: claimed.connection_id, system: claimed.system.id };
  if (hole.kind === "connection") {
    const far = farSystem(hole.far, view);
    row.holeType = typeOf(hole.near);
    row.class = far.class === null ? null : { text: far.class, inferred: false };
    row.far = far;
    row.line = hole.line;
    row.outline = { connection: hole.line.id, system: far.id };
  } else if (hole.kind === "unknown") {
    const u = hole.unknown;
    row.holeType = typeOf(u);
    row.class = u.class === null ? null : { text: u.class, inferred: u.class_inferred };
    row.line = u;
  }
  row.kindWarning = kindWarning(row);
  row.warnings = warningsOf(row);
  return row;
}

/** That a claimed signature's kind isn't Wormhole (W22). A conflicting
 * claim's isn't said: where it leads isn't settled. */
function kindWarning({ sig, far }: WormholeRow): string | null {
  if (sig === null || far === null) return null;
  const kind = kindOf(sig.scan_group, sig.group).name;
  return kind === "Wormhole" ? null : `Its kind is ${kind}, but it leads to ${far.name}.`;
}

/** What Rust found that can't all be true (#261), a conflicting claim at
 * either end (W23), and a kind that isn't Wormhole. */
function warningsOf({ hole, line, kindWarning }: WormholeRow): string[] {
  if (hole.kind === "conflict") return [conflictText(hole.claimants)];
  const ends = hole.kind === "connection" ? [hole.near, hole.far] : [];
  const typed = hole.kind === "unknown" ? [hole.unknown] : ends;
  const warnings: string[] = [];
  if (typed.some((w) => w.no_type_fits)) warnings.push(NO_TYPE_FITS);
  for (const w of typed) {
    if (w.overridden_class !== null) warnings.push(overriddenText("Class", w.overridden_class, w.class));
  }
  if (line !== null && line.overridden_size !== null) {
    warnings.push(overriddenText("Size", line.overridden_size, line.size));
  }
  for (const w of ends) {
    if (w.conflict && w.sig_id !== null) warnings.push(claimedTooText(w.sig_id));
  }
  if (kindWarning !== null) warnings.push(kindWarning);
  return warnings;
}

function typeOf(w: Pick<WormholeLine, "hole_type" | "inferred_hole_type">): Shown | null {
  if (w.hole_type !== null) return { text: w.hole_type, inferred: false };
  return w.inferred_hole_type === null ? null : { text: w.inferred_hole_type, inferred: true };
}

/** The system `far` is in. A connection's ends are on the view with it. */
function farSystem(far: WormholeLine, view: WormholesView): FarSystem {
  const card = view.systems.find((s) => s.id === far.system);
  const { id, name, class: cls, label, home } = card ?? {
    id: far.system,
    name: String(far.system),
    class: null,
    label: null,
    home: false,
  };
  return { id, name, class: cls, label, home };
}
