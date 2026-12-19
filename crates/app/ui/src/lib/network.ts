/**
 * The Network button: which one status it shows, of Tor's and the active
 * map's peers'. The menu under it has them all.
 */
import type { MapEntry, TorState } from "./bindings";
import { peerCountText } from "./sharing";

export interface NetworkStatus {
  text: string;
  /** Whether it shows in the danger style. */
  trouble: boolean;
  /** Whether it is the peer count of a gated map, marked 🔒. */
  gated: boolean;
}

/** The first that applies: Tor not connected, then the peers of the active
 * `map`, if there is one. */
export function networkStatus(tor: TorState, map: MapEntry | null): NetworkStatus {
  switch (tor.kind) {
    case "Failed":
      return { text: "Tor offline", trouble: true, gated: false };
    case "Bootstrapping":
      return { text: `Tor ${tor.percent} %`, trouble: false, gated: false };
    case "Ready":
      if (map === null) return { text: "Tor connected", trouble: false, gated: false };
      return { text: peerCountText(map), trouble: map.refusal !== null, gated: map.gated };
  }
}
