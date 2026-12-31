// The side panels' rules for closing and swapping (ADR 0016 rules 5, 16,
// 17; spec #316 §11.2, §11.3): a field being edited commits before a panel
// closes or swaps, and nothing typed is dropped. Which panel is open is in
// `openPanel.svelte.ts`.

import { ClosingHooks, provideClosingSurface } from "./closingSurface";
import { isUnhandledEsc, type HandledKey, type KeyPress } from "./keys";
import { markHandled } from "./shortcuts";

/**
 * Whether a key pressed inside a side panel closes it, as its × does: Esc
 * that no inner layer (a changed field, a search's list, a question) has
 * handled (rule 16).
 */
export function closesPanel(event: KeyPress): boolean {
  if (!isUnhandledEsc(event) || event.isComposing) return false;
  return !(event.altKey || event.ctrlKey || event.metaKey || event.shiftKey);
}

/** A side panel, as its map view holds it. */
export interface Committable {
  /** Commits a field being edited in it; whether nothing uncommitted is left. */
  commit(): Promise<boolean>;
  /** Opens the row of the wormhole with this signature and brings it into
   * view: only a System panel has rows. */
  openRow?(sigId: string): Promise<void>;
}

/**
 * Makes the panel being initialised a closing surface: every editable
 * field drawn in it registers itself. Returns the panel's commit, run
 * before it closes or swaps (rule 5): whether nothing uncommitted is left.
 * A failed commit keeps its field open, and the panel then stays. Call
 * during the panel's component init.
 */
export function panelSurface(): () => Promise<boolean> {
  const fields = new ClosingHooks();
  provideClosingSurface({ onClosing: fields.add });
  return async () => fields.run();
}

/** A panel's keydown: Esc that no inner layer handled closes it, as its ×
 * does (rule 17). */
export function closesOnEsc(onClose: () => void) {
  return (event: HandledKey): void => {
    if (!closesPanel(event)) return;
    markHandled(event);
    onClose();
  };
}

/** A panel's runner for its edits: a refused one is reported through
 * `onError`. Says whether it worked, so a form can stay open with its
 * draft when it didn't (#294). */
export function reportingRun(onError: (e: unknown) => void) {
  return async (edit: () => Promise<unknown>): Promise<boolean> => {
    try {
      await edit();
      return true;
    } catch (e) {
      onError(e);
      return false;
    }
  };
}
