/** The key event properties the field keys read. */
export interface KeyPress {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  isComposing: boolean;
}

/**
 * Whether `event` submits a multi-line field: Cmd+Enter (macOS) or
 * Ctrl+Enter. Enter alone adds a line there (ADR 0016 rule 19's exception).
 */
export function isSubmitChord(event: KeyPress): boolean {
  return event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.isComposing;
}
