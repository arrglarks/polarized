// The rows of the System panel's Wormholes section (spec #585, W2 to W4): one
// for each wormhole of a system that has a signature there, whether the map
// draws it as a connection or as an unknown system. Which signatures are
// wormholes, and what each row reads of the view, is worked out here and
// nowhere else. Rust works out the facts (ADR 0008); this only joins them.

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
import type { Outline } from "./flow";
import type { Shown } from "./unknown";

/** What the rows read of the map's view. */
export type WormholesView = Pick<MapView, "systems" | "connections" | "unknowns">;

/** What the map has for a row's wormhole. */
export type Hole =
  /** A connection: `near` is its wormhole in this system, `far` the other. */
  | { kind: "connection"; line: ConnectionLine; near: WormholeLine; far: WormholeLine }
  | { kind: "unknown"; unknown: UnknownSystem }
  /** A conflicting claim: which connection's it is isn't settled (W23). */
  | { kind: "conflict"; claimants: Claimant[] }
  /** Only a removed connection claims its signature (ADR 0011), so the map
   * shows nothing for it. */
  | { kind: "removed" };

export interface WormholeRow {
  /** Which wormhole of the system it is: its sig ID here. */
  key: string;
  sig: SignatureLine;
  hole: Hole;
  /** The hole type on this side, entered or else inferred. */
  holeType: Shown | null;
  /** The class it leads into. */
  class: Shown | null;
  /** The system it leads to, once known. */
  far: FarSystem | null;
  /** Its size, life and mass, for `shortState` and `connectionLabel`. */
  line: ConnectionLine | UnknownSystem | null;
  /** Some of its facts can't all be true (#261), or its claim conflicts. */
  warning: boolean;
  /** What hovering or focusing the row outlines on the map (W12). */
  outline: Outline | null;
}

/** The rows of the wormholes in `card`'s system, in the order they show:
 * by sig ID, as Rust sends the signatures. */
export function systemWormholes(card: SystemCard, view: WormholesView): WormholeRow[] {
  return card.signatures.flatMap((sig) => {
    const hole = holeOf(sig, card.id, view);
    return hole === null ? [] : [rowOf(sig, hole, view)];
  });
}

/** The wormhole signature `sig` of `system` is, or `null` if it isn't one.
 * A claimed signature is, whatever its kind (W3). */
function holeOf(sig: SignatureLine, system: number, view: WormholesView): Hole | null {
  if (sig.conflict.length > 0) return { kind: "conflict", claimants: sig.conflict };
  for (const line of view.connections) {
    const [a, b] = [line.a_wormhole, line.b_wormhole];
    for (const [near, far] of [[a, b], [b, a]]) {
      if (near.system === system && near.sig_id === sig.sig_id) {
        return { kind: "connection", line, near, far };
      }
    }
  }
  const unknown = view.unknowns.find((u) => u.system === system && u.sig_id === sig.sig_id);
  if (unknown) return { kind: "unknown", unknown };
  const wormhole = sig.scan_group === "Signature" && sig.group === "Wormhole";
  return wormhole ? { kind: "removed" } : null;
}

function rowOf(sig: SignatureLine, hole: Hole, view: WormholesView): WormholeRow {
  const row: WormholeRow = {
    key: sig.sig_id,
    sig,
    hole,
    holeType: null,
    class: null,
    far: null,
    line: null,
    warning: sig.warning || hole.kind === "conflict",
    outline: sig.far_end && { connection: sig.far_end.connection_id, system: sig.far_end.system.id },
  };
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
  return row;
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
