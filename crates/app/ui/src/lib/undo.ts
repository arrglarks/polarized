/**
 * The undo toast (ADR 0016 rules 12–14, 23). Rust keeps what to undo and
 * decides whether the token still works; this words the toast and recognises
 * the shortcut that presses its Undo.
 */
import type { Notice, UndoAction } from "./bindings";
import { plural } from "./plural";

/** Rust's notice of an undoable action. */
export type Undoable = Extract<Notice, { kind: "Undoable" }>;

/** What the toast says: what was done, and then how many systems that hid or
 * will hide, or that only online characters still show the chain (D24 of
 * #745). */
export function toastText({
  action,
  hidden,
  until_panel_closes,
}: Pick<Undoable, "action" | "hidden" | "until_panel_closes">): string {
  const done = undoText(action);
  if (hidden > 0) {
    const systems = plural(hidden, "system");
    if (until_panel_closes) {
      return `${done}. ${systems} ${hidden === 1 ? "hides" : "hide"} once you close the panel.`;
    }
    return `${done}. ${systems} ${hidden === 1 ? "is" : "are"} now hidden.`;
  }
  if ("only_while_online" in action && action.only_while_online) {
    return `${done}. Its chain now shows only while a character is online in it.`;
  }
  return done;
}

/**
 * What the toast says was done: past tense, verb first, naming the object
 * by its glossary noun (spec #316 §3.1).
 */
export function undoText(action: UndoAction): string {
  switch (action.kind) {
    case "Removed":
      if (action.connections === 1) return "Removed the connection";
      return `Removed ${plural(action.connections, "connection")}`;
    case "RemovedSignature": {
      const connections = action.to.length === 1 ? "connection" : "connections";
      return `Removed ${action.sig_id} and its ${connections} to ${listed(action.to)}`;
    }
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
    case "RemovedHome":
      return `Removed home ${action.system}`;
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

/** "J150401", "J150401 and Jita", "J150401, J123456 and Jita". */
function listed(names: string[]): string {
  const last = names.at(-1) ?? "";
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${last}` : last;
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
