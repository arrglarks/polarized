/**
 * Ctrl+V into the map and what the user is told about it. Whether text is
 * a probe scan, and what it changes, is decided in Rust (`paste_scan`); the
 * outcome arrives as a notice.
 */
import type { GateRefusal, Notice } from "./bindings";
import { undoText } from "./undo";

/** The one line a notice is shown as. */
export function noticeText(notice: Notice): string {
  switch (notice.kind) {
    case "BackgroundFailure":
      return notice.message;
    case "PasteAccepted": {
      const parts = [
        notice.added > 0 && `${notice.added} added`,
        notice.updated > 0 && `${notice.updated} updated`,
        notice.missing.length > 0 && `${notice.missing.length} not in the scan`,
      ].filter(Boolean);
      const summary = parts.length > 0 ? parts.join(", ") : "nothing new";
      return `Scan pasted into ${notice.system_name}: ${summary}`;
    }
    case "PasteWaiting":
      return `Scan waiting: checking how ${notice.character} got to ${notice.system_name}.`;
    case "PasteIgnored":
      return `Scan ignored: ${notice.reason}`;
    case "Undoable":
      return undoText(notice.action);
    case "GatedMapCreated":
      return `Switch on a character for ${notice.name} in the Characters menu to start syncing.`;
    case "GatedMapJoined":
      return `Switch on a character for ${notice.name} in the Characters menu: the map can't arrive until one passes.`;
    case "AddressesAdded":
      return addressesAddedText(notice.name, notice.added);
    case "PeerDropped":
      return `Dropped ${notice.peer} from ${notice.map}: ${droppedWhy(notice.gate)}.`;
    case "CharacterSwitchedOff":
      return `${notice.character} left the allowed corps, so it's switched off in ${notice.map}. Members no longer see its jumps or where it is.`;
    case "LastCharacterGone":
      return `${notice.character} left the allowed corps. With no character in them, you're disconnected from ${notice.map}: you keep your copy, but get no new updates.`;
    case "RemovedFromAcl":
      return notice.last
        ? `Removed from this map's ACL: ${notice.character} is switched off. With no character left, you're disconnected from ${notice.map}: you keep your copy, but get no new updates.`
        : `Removed from this map's ACL: ${notice.character} is switched off in ${notice.map}. Members no longer see its jumps or where it is.`;
    case "EsiUnreachableInGrace":
      return `EVE servers unreachable: members of ${notice.map} checked in the last 24 h keep syncing; new ones wait.`;
  }
}

/** What an invite to `map`, which this installation was in, added to it. */
function addressesAddedText(map: string, added: number): string {
  if (added === 0) return "You already had every address in this invite; trying them again.";
  return `Added ${added} ${added === 1 ? "address" : "addresses"} to ${map}.`;
}

/** Why a re-check dropped a peer. */
function droppedWhy(gate: GateRefusal): string {
  switch (gate) {
    case "NotAllowed":
      return "none of its characters is in an allowed corp or alliance any more";
    case "Unverifiable":
      return "its characters couldn't be checked with the EVE servers for over 24 h";
    case "BadToken":
      return "none of its characters can be verified any more";
    case "NotAdmitted":
      return "none of its characters is on the map's ACL any more";
  }
}

/** The question asked about `count` signatures of `system` that a scan of it
 * didn't contain. */
export function offerText(system: string, count: number): string {
  return count === 1
    ? `1 signature in ${system} wasn't in this scan — remove it?`
    : `${count} signatures in ${system} weren't in this scan — remove them?`;
}
