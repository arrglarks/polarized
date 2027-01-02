/**
 * Words for sharing a map: Tor's progress, how a map stands with its peers
 * and each peer's state. Rust sends state and timestamps; ages are worked
 * out here against the 1 s clock.
 */
import { agoText } from "./ago";
import { gatedWithoutCharacterText } from "./characters";
import { nameOrId } from "./verdict";
import type {
  EntityName,
  GateCharacterLine,
  GateStanding,
  MapEntry,
  MapId,
  PeerLine,
  PeerRefusal,
  TorState,
} from "./bindings";

/** Tor's progress for the Network menu, such as "Connecting to Tor… 40 %". */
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

/** What Tor's state means for syncing. */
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
    case "OnlineIndirect":
      return "online, not directly connected";
    case "NotOnline":
      return "not online";
    case "Unreachable":
      return `unreachable since ${agoText(state.since, now)}`;
    case "Refused":
      // Not the peer's doing: this member had no gate token to show it.
      return state.reason.kind === "NoGateToken"
        ? `not synced: ${refusalText(state.reason)}`
        : `refused: ${refusalText(state.reason)}`;
    case "Dropped": {
      const minutes = Math.ceil((state.retry_at - now) / 60_000);
      return minutes > 0
        ? `dropped: no character allowed, tried again in ${minutes} min`
        : "dropped: no character allowed, trying again";
    }
  }
}

/** Where a peer's gate character stands, as this member last checked it. */
export function gateStandingText(gate: GateStanding, now: number): string {
  switch (gate.kind) {
    case "Passes":
      return `passes · checked ${agoText(gate.checked_at, now)}`;
    case "Grace": {
      const left = Math.max(0, Math.ceil((gate.until - now) / 3_600_000));
      return `ESI unreachable, passing on the check from ${agoText(gate.checked_at, now)}, ${left} h left`;
    }
    case "NotAllowed":
      return "not allowed";
    case "NotAdmitted":
      return "not on the ACL";
    case "Unverifiable":
      return "can't be checked: ESI unreachable";
  }
}

/** A gate character's "corp · alliance", with raw IDs ESI hasn't named yet. */
export function affiliationText(line: GateCharacterLine): string {
  return [line.corporation, line.alliance]
    .filter((e): e is EntityName => e !== null)
    .map(nameOrId)
    .join(" · ");
}

/** Which of your characters a gated map's members see. */
export function shownAsText(names: string[]): string {
  return names.length === 0
    ? "You're shown as nobody yet: switch a character on in the Characters menu"
    : `You're shown as ${names.join(", ")}`;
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
      switch (refusal.peer) {
        case "Older":
          return "it runs an older version of Polarized";
        case "Newer":
          return "it runs a newer version of Polarized: update to sync with it";
        case "OtherKind":
          return "it runs an incompatible version";
      }
    case "OurCharactersRefused":
      switch (refusal.gate) {
        case "NotAllowed":
          return "none of your characters switched on for this map is in an allowed corporation or alliance";
        case "BadToken":
          // A version from before narrowed tokens (#630) can't say so itself.
          return "it couldn't verify your characters; it may need to update Polarized";
        case "Unverifiable":
          return "it couldn't check your characters with EVE's servers; trying again";
        case "NotAdmitted":
          return "none of your characters switched on for this map is on its ACL";
      }
    case "TheirCharactersRefused":
      switch (refusal.gate) {
        case "NotAllowed":
          return "none of its characters is in an allowed corporation or alliance";
        case "BadToken":
          return "its characters couldn't be verified";
        case "Unverifiable":
          return "its characters couldn't be checked with EVE's servers";
        case "NotAdmitted":
          return "none of its characters is on the map's ACL";
      }
    case "NoGateToken":
      return "none of your characters switched on for this map could get a gate token from EVE's login server; trying again";
  }
}

/** Why some peer of a map won't sync, as a sentence for the map. */
export function mapRefusalText(refusal: PeerRefusal): string {
  const text = refusalText(refusal);
  // Not a peer's doing, so not "A peer refused".
  if (refusal.kind === "NoGateToken") return `${text[0].toUpperCase()}${text.slice(1)}.`;
  return `A peer refused: ${text}.`;
}

/**
 * The red line on a map's waiting screen, if any: a gated map with no
 * character switched on (`gatedMapsWithoutCharacter`, from the `characters`
 * topic) can't sync at all, so that comes before any peer's refusal.
 */
export function waitingTroubleText(
  map: MapEntry,
  gatedMapsWithoutCharacter: MapId[],
): string | null {
  if (gatedMapsWithoutCharacter.includes(map.map_id)) {
    return gatedWithoutCharacterText(map.name);
  }
  return map.refusal ? mapRefusalText(map.refusal) : null;
}

/** When a peer last synced, such as "synced 2 min ago" or "not synced yet". */
export function syncedText(syncedAt: number | null, now: number): string {
  return syncedAt === null ? "not synced yet" : `synced ${agoText(syncedAt, now)}`;
}

/**
 * How a map stands with its peers, for the Network menu: "2/3 peers" or "no
 * peers yet".
 */
export function peerCountText(map: MapEntry): string {
  if (map.known_peers === 0) return "no peers yet";
  return `${map.reachable_peers}/${map.known_peers} peer${map.known_peers === 1 ? "" : "s"}`;
}

/** What an invite to `map`, which this installation is in already, does. */
export function alreadyInText(map: string): string {
  return `You're already in ${map}. This only adds the invite's addresses.`;
}

/** Whether `text` is worth sending to `join_map`; Rust says what's wrong. */
export function canJoin(text: string): boolean {
  return text.trim() !== "";
}
