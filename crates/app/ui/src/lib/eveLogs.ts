/**
 * Words for reading EVE's logs, in Settings (N1 of #541), in the Characters
 * menu (N2 and N3) and in the notices (N4).
 */
import type { EsiReason, EveLogs, JumpSource, LogNotice, LogStatus } from "./bindings";

/** What reading the logs has come to, such as "Reading /home/arr/…". */
export function logStatusText(status: LogStatus): string {
  switch (status.kind) {
    case "Looking":
      return "Looking for EVE's logs…";
    case "NotFound":
      return "No EVE logs found on this computer";
    case "Reading":
      return `Reading ${status.path}`;
    case "CantRead":
      return `Can't read ${status.path}`;
  }
}

/** Why no logs can be read, in short, or `null` if nothing is wrong. */
export function logTrouble(status: LogStatus | null): string | null {
  switch (status?.kind) {
    case "NotFound":
      return "Not found";
    case "CantRead":
      return "Can't read";
    default:
      return null;
  }
}

/** What the Characters menu says a character's jumps come from, and why if not the logs. */
export function jumpSourceText(source: JumpSource): { text: string; reason: string | null } {
  switch (source.kind) {
    case "Log":
      return { text: "Jumps from EVE's logs", reason: null };
    case "Esi":
      return { text: "Jumps from EVE's servers", reason: reasonText(source.reason) };
  }
}

function reasonText(reason: EsiReason): string {
  switch (reason) {
    case "NoLog":
      return "No current chat log on this computer. If EVE runs here, check that it logs chat.";
    case "MissedJump":
      return "The chat log missed a jump.";
    case "Mismatch":
      return "The chat log didn't match EVE's servers.";
    case "Unreadable":
      return "The chat log can't be read.";
    case "NotUnderstood":
      return "Polarized can't read system changes in this chat log. The game's language may not be supported.";
  }
}

/** Where the user can allow Polarized to read the folder, if it can't be
 * read and this is a Mac. Null otherwise. */
export function permissionText(logs: EveLogs): string | null {
  if (!logs.on_a_mac || logs.status?.kind !== "CantRead") return null;
  return "Check that Polarized may read it: System Settings > Privacy & Security > Files and Folders.";
}

/** What a notice about EVE's logs says, beside its "Choose folder…". */
export function logNoticeText(notice: LogNotice): string {
  switch (notice.kind) {
    case "CantRead":
      return `Can't read EVE's logs in ${notice.path}. Jumps come from EVE's servers.`;
    case "MacHint":
      return "Polarized can map jumps within a second by reading EVE's logs.";
  }
}
