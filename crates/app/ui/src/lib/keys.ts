// The key presses the app's layers read (ADR 0016 rules 16, 19). Each
// layer reads only a few properties, so it can be tested with plain objects.

/** The properties of a key press that the app's key handlers read. A
 * `KeyboardEvent` has them all. */
export interface KeyPress {
  key: string;
  /** Set once a nearer layer has handled it (`markHandled`). */
  defaultPrevented?: boolean;
  isComposing?: boolean;
  altKey?: boolean;
  ctrlKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
}

/** A key press a layer may mark handled (`markHandled`). */
export type HandledKey = KeyPress & { preventDefault(): void };

/**
 * Whether `event` is Esc that no nearer layer has handled: a field that
 * reverted, a list that closed or a question that cancelled marks its Esc
 * handled, and the next layer out then leaves it alone (rule 16).
 */
export function isUnhandledEsc(event: KeyPress): boolean {
  return event.key === "Escape" && !event.defaultPrevented;
}

/**
 * Whether `event` submits a multi-line field: Cmd+Enter (macOS) or
 * Ctrl+Enter. Enter alone adds a line there (ADR 0016 rule 19's exception).
 */
export function isSubmitChord(event: KeyPress): boolean {
  return event.key === "Enter" && !!(event.metaKey || event.ctrlKey) && !event.isComposing;
}
