// What a member can change about a wormhole from its row in the System panel
// (spec #585 §7, W15). A connection keeps its facts itself and an unknown
// system keeps them on its signature, so each edit has two commands: which
// one a row's wormhole takes is chosen here. The Connection and Unknown
// panels each have one kind of wormhole, and call its commands. A connection is
// reached by its ID, so it needs no signature on this side.

import {
  commands,
  type EolStage,
  type HoleTypeEnd,
  type MapId,
  type MassState,
  type Size,
  type UtcMillis,
  type WormholeLine,
} from "./bindings";
import type { Claim } from "./connectionClaims.svelte";
import type { OnMap } from "./systemWormholes";

/** The edits of one side of a wormhole, as `WormholeEdits`. */
export interface SideEdits {
  /** The end its hole type field suggests types for. */
  end: HoleTypeEnd;
  /** Sets its hole type; `""` clears it. */
  setHoleType: (code: string) => Promise<unknown>;
  /** The claim of a signature for it, or with `null` the un-claim of the one
   * there, for `OpenRow.claim` to send. An unknown system is on its signature
   * for good. */
  claim: ((sigId: string | null) => Claim) | null;
  /** Clears the class set by hand on its signature, which the known far
   * system overrides. */
  clearClass: (() => Promise<unknown>) | null;
}

/** One wormhole's edits. Each writes only itself, and rejects if Rust refuses
 * it. `null` in place of a value clears it; an edit that is `null` itself
 * doesn't apply to the wormhole. */
export interface WormholeEdits {
  /** The side in the row's system. */
  near: SideEdits;
  /** The side in the system it leads to, once that is known. */
  far: SideEdits | null;
  /** Sets the class it leads into by hand. A connection's far system gives
   * its class. */
  setClass: ((value: string | null) => Promise<unknown>) | null;
  /** Sets its size by hand. */
  setSize: (value: Size | null) => Promise<unknown>;
  /** Reports its end of life, seen now. */
  setEol: (stage: EolStage | null) => Promise<unknown>;
  /** Reports its mass left, seen now. */
  setMass: (mass: MassState | null) => Promise<unknown>;
  /** Sets when it was first seen, in Unix ms. An unknown system's is when its
   * signature was added, which can't be changed. */
  setFirstSeen: ((at: UtcMillis) => Promise<unknown>) | null;
  /** Marks it collapsed. An unknown system can't be. */
  markCollapsed: (() => Promise<unknown>) | null;
}

/** The edits of `onMap` on the map `mapId`, or `null` while the map doesn't
 * show it as one wormhole: its claim conflicts, or its connection was
 * removed. */
export function wormholeEdits(mapId: MapId, onMap: OnMap): WormholeEdits | null {
  switch (onMap.kind) {
    case "connection": {
      const { id } = onMap.line;
      const sideOf = ({ system, sig_id: sig }: WormholeLine): SideEdits => ({
        end: { kind: "Connection", connection: id, system_id: system },
        setHoleType: (code) => commands.setHoleType(mapId, id, system, code),
        claim: (sigId) => (connection) => commands.claimSignature(mapId, connection, system, sigId),
        clearClass: sig === null ? null : () => commands.setSignatureClass(mapId, system, sig, null),
      });
      return {
        near: sideOf(onMap.near),
        far: sideOf(onMap.far),
        setClass: null,
        setSize: (size) => commands.setConnectionSize(mapId, id, size),
        setEol: (stage) => (stage ? commands.reportEol(mapId, id, stage) : commands.clearEol(mapId, id)),
        setMass: (mass) => (mass ? commands.reportMass(mapId, id, mass) : commands.clearMass(mapId, id)),
        setFirstSeen: (at) => commands.setFirstSeen(mapId, id, at),
        markCollapsed: () => commands.markCollapsed(mapId, id),
      };
    }
    case "unknown": {
      const { system, sig_id: sig } = onMap.unknown;
      return {
        near: {
          end: { kind: "Unknown", system_id: system, sig_id: sig },
          setHoleType: (code) => commands.setSignatureHole(mapId, system, sig, code),
          claim: null,
          clearClass: null,
        },
        far: null,
        setClass: (value) => commands.setSignatureClass(mapId, system, sig, value),
        setSize: (size) => commands.setSignatureSize(mapId, system, sig, size),
        setEol: (stage) =>
          stage
            ? commands.reportSignatureEol(mapId, system, sig, stage)
            : commands.clearSignatureEol(mapId, system, sig),
        setMass: (mass) =>
          mass
            ? commands.reportSignatureMass(mapId, system, sig, mass)
            : commands.clearSignatureMass(mapId, system, sig),
        setFirstSeen: null,
        markCollapsed: null,
      };
    }
    case "conflict":
    case "removed":
      return null;
  }
}
