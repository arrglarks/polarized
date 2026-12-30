/**
 * The undo toast (ADR 0016 rules 12–14, 23). Rust keeps what to undo and
 * decides whether the token still works; this words the toast and recognises
 * the shortcut that presses its Undo.
 */
import type { UndoAction } from "./bindings";
import { plural } from "./removal";

/**
 * What the toast says was done: past tense, verb first, naming the object
 * by its glossary noun (spec #316 §3.1).
 */
export function undoText(action: UndoAction): string {
  switch (action.kind) {
    case "Removed":
      if (action.systems > 0) return `Removed ${plural(action.systems, "system")}`;
      if (action.connections === 1) return "Removed the connection";
      return `Removed ${plural(action.connections, "connection")}`;
    case "Pointed":
      return `Pointed ${action.sig_id} at ${action.to}`;
    case "Switched":
      return `Switched ${action.from} to ${action.to}`;
    case "SetUnknown":
      return `Set ${action.sig_id} back to unknown`;
    case "Kept":
      return `Kept ${action.sig_id} as the hole to ${action.to}`;
    case "Unpinned":
      return `Unpinned ${action.system}`;
    case "RemovedSystem":
      return `Removed ${action.system}`;
    case "DeletedSignatures":
      if (action.sig_ids.length === 1) return `Deleted signature ${action.sig_ids[0]}`;
      return `Deleted ${plural(action.sig_ids.length, "signature")}`;
    case "ReportedMass":
      return `Reported ${action.reported_on} mass ${action.mass.toLowerCase()}`;
    case "MarkedCollapsed":
      return `Marked ${action.connection} collapsed`;
    case "RemovedPrivateDestination":
      return `Removed private destination ${action.system}`;
    case "RemovedMapDestination":
      return `Removed map-wide destination ${action.system}`;
    case "TidiedUp":
      return "Tidied up the map";
  }
}

/** The keys of a keydown the shortcut reads. */
export type UndoKeys = Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey">;

/** Whether `e` is Cmd+Z (on macOS, `mac`) or Ctrl+Z: no redo, no others. */
export function isUndoShortcut(e: UndoKeys, mac: boolean): boolean {
  const command = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  return command && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "z";
}

/** Whether the app runs on macOS, where the shortcut is Cmd+Z. */
export function onMac(): boolean {
  return /Mac/.test(navigator.platform || navigator.userAgent);
}
