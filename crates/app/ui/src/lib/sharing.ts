/**
 * Words for sharing a map: Tor's progress, how a map stands with its peers
 * and each peer's state. Rust sends state and timestamps; ages are worked
 * out here against the 1 s clock.
 */
import type { MapEntry, PeerLine, TorState } from "./bindings";

/** How long ago `at` was, at `now` (both UTC ms), such as "3 min ago". */
export function agoText(at: number, now: number): string {
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 60) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 120) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `${hours} h ago`;
  return `${Math.round(hours / 24)} days ago`;
}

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
      return `refused: ${state.reason}`;
  }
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
