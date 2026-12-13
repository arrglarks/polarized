/**
 * Words for sharing a map: Tor's progress, how a map stands with its peers
 * and each peer's state. Rust sends state and timestamps; ages are worked
 * out here against the 1 s clock.
 */
import { agoText } from "./ago";
import type { MapEntry, PeerLine, PeerRefusal, TorState } from "./bindings";

/** Tor's progress for the header, such as "Tor 40 %". */
export function torText(tor: TorState, now: number): string {
  switch (tor.kind) {
    case "Bootstrapping":
      return `Connecting to Tor… ${tor.percent} %`;
    case "Ready":
      return "Tor connected";
    case "Failed": {
      const seconds = Math.max(0, Math.ceil((tor.retrying_at - now) / 1000));
      return seconds > 0
        ? `Tor couldn't connect; retrying in ${seconds} s`
        : "Tor couldn't connect; retrying";
    }
  }
}

/** A longer word on Tor, for the header's tooltip. */
export function torHelp(tor: TorState): string {
  return tor.kind === "Ready"
    ? "Maps sync with their members over Tor."
    : "Maps work offline in the meantime; they sync once Tor is connected.";
}

/** One peer's state, such as "unreachable since 5 min ago". */
export function peerStateText(state: PeerLine, now: number): string {
  switch (state.kind) {
    case "Connecting":
      return "connecting";
    case "Connected":
      return "connected";
    case "Unreachable":
      return `unreachable since ${agoText(state.since, now)}`;
    case "Refused":
      return `refused: ${refusalText(state.reason)}`;
  }
}

/** Why a peer won't sync, such as "it is on another epoch of the map". */
export function refusalText(refusal: PeerRefusal): string {
  switch (refusal.kind) {
    case "NotAMember":
      return "it couldn't prove it is a member of the map";
    case "NoDocument":
      return "neither side has the map yet";
    case "NewerEpoch":
      return "it is on a newer epoch of the map";
    case "OtherEpoch":
      return "it is on another epoch of the map";
    case "UnsupportedVersion":
      return "it runs an incompatible version";
    // PROTOTYPE (#181): the gate's refusals.
    default:
      return protoGateText((refusal as { kind: string }).kind);
  }
}

// PROTOTYPE (#181)
function protoGateText(kind: string): string {
  switch (kind) {
    case "NotAllowed":
      return "it found none of your switched-on characters in an allowed corp or alliance (EVE can take up to an hour to show a new member; it tries again then)";
    case "BadToken":
      return "it couldn't verify your gate login; log in for gating again";
    case "Unverifiable":
      return "it can't reach the EVE servers to check your characters, and hasn't checked them before; it tries again on its own";
    default:
      return kind;
  }
}

/** Why some peer of a map won't sync, as a sentence for the map. */
export function mapRefusalText(refusal: PeerRefusal): string {
  return `A peer refused: ${refusalText(refusal)}.`;
}

/** When a peer last synced, such as "synced 2 min ago" or "not synced yet". */
export function syncedText(syncedAt: number | null, now: number): string {
  return syncedAt === null ? "not synced yet" : `synced ${agoText(syncedAt, now)}`;
}

/**
 * How a map stands with its peers, for the peers button: "2/3 peers" or "no
 * peers yet".
 */
export function peerCountText(map: MapEntry): string {
  if (map.known_peers === 0) return "no peers yet";
  return `${map.reachable_peers}/${map.known_peers} peer${map.known_peers === 1 ? "" : "s"}`;
}

/** Whether `text` is worth sending to `join_map`; Rust says what's wrong. */
export function canJoin(text: string): boolean {
  return text.trim() !== "";
}
