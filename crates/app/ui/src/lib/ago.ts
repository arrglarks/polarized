/**
 * How long ago something happened, in words, for every age the UI shows
 * against the 1 s clock: peers' sync and reachability, and stale presence.
 */

/** How long ago `at` was, at `now` (both UTC ms), such as "3 min ago". */
export function agoText(at: number, now: number): string {
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 60) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 120) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `${hours} h ago`;
  return `${Math.round(hours / 24)} days ago`;
}
