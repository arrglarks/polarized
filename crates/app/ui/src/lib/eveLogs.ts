/** Words for reading EVE's logs, in Settings (N1 of #541). */
import type { LogStatus } from "./bindings";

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
