/** Words for reading EVE's logs, in Settings (N1 of #541). */
import type { EveLogs, LogStatus } from "./bindings";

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

/** Where the user can allow Polarized to read the folder, if it can't be
 * read and this is a Mac. Null otherwise. */
export function permissionText(logs: EveLogs): string | null {
  if (!logs.on_a_mac || logs.status?.kind !== "CantRead") return null;
  return "Check that Polarized may read it: System Settings > Privacy & Security > Files and Folders.";
}
