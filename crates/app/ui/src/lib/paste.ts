/**
 * Ctrl+V into the map and what the user is told about it. Whether text is
 * a probe scan, and what it changes, is decided in Rust (`paste_scan`); the
 * outcome arrives as a notice.
 */
import type { Notice } from "./bindings";
import { mapsLinkedText } from "./characters";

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
    case "PasteIgnored":
      return `Scan ignored: ${notice.reason}`;
    case "MapsLinked":
      return mapsLinkedText(notice.character, notice.maps);
  }
}

/** The question asked about signatures a scan didn't contain. */
export function offerText(count: number): string {
  return count === 1
    ? "1 signature wasn't in this scan — remove it?"
    : `${count} signatures weren't in this scan — remove them?`;
}

/**
 * Whether a paste aimed at `target` belongs to a text field rather than to
 * the selected system.
 */
export function isTextEntry(
  target: { tagName?: string; isContentEditable?: boolean } | null,
): boolean {
  if (target === null) return false;
  return (
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.isContentEditable === true
  );
}
