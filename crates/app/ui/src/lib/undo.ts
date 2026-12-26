/**
 * The undo toast (ADR 0016 rules 12–14, 23). Rust keeps what to undo and
 * decides whether the token still works; this words the toast, times it
 * and recognises the shortcut that presses its Undo.
 */
import type { UndoAction } from "./bindings";
import { plural } from "./removal";

/** How long the undo toast shows, not counting time it is held. */
export const UNDO_MS = 15_000;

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
    case "DeletedSignatures":
      if (action.sig_ids.length === 1) return `Deleted signature ${action.sig_ids[0]}`;
      return `Deleted ${plural(action.sig_ids.length, "signature")}`;
    case "ReportedMass":
      return `Reported ${action.reported_on} mass ${action.mass.toLowerCase()}`;
    case "MarkedCollapsed":
      return `Marked ${action.connection} collapsed`;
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

/** Why a popup is held: the pointer is over it, focus is inside it, the
 * window doesn't have focus, or a follow-up question in it is open. */
export type HoldReason = "pointer" | "focus" | "window" | "question";

export type HoldTimer = {
  /** Pauses the countdown for `reason`. */
  hold(reason: HoldReason): void;
  /** Ends the hold for `reason`; with no hold left it resumes with the time that was left. */
  release(reason: HoldReason): void;
  /** Cancels it for good. */
  stop(): void;
};

/** Calls `expired` after `ms`, not counting time spent held. */
export function holdTimer(ms: number, expired: () => void): HoldTimer {
  let left = ms;
  let startedAt = 0;
  let handle: ReturnType<typeof setTimeout> | null = null;
  let stopped = false;
  const holds = new Set<HoldReason>();

  const run = () => {
    if (stopped || handle !== null || holds.size > 0) return;
    startedAt = Date.now();
    handle = setTimeout(() => {
      handle = null;
      stopped = true;
      expired();
    }, left);
  };
  const pause = () => {
    if (handle === null) return;
    clearTimeout(handle);
    handle = null;
    left -= Date.now() - startedAt;
  };

  run();
  return {
    hold(reason) {
      holds.add(reason);
      pause();
    },
    release(reason) {
      holds.delete(reason);
      run();
    },
    stop() {
      pause();
      stopped = true;
    },
  };
}
