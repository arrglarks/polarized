/**
 * Where characters are shown, from the `presence` topic. Rust pushes it only
 * when it changes (ADR 0008), so a still `last_heard_at` is no sign of
 * trouble for our own characters: Rust marks them `stale` when polling
 * them fails. Peers' characters (M2) are aged here instead: one not heard
 * from for 150 s is stale (#30).
 */
import type { PresenceEntry } from "./bindings";

/** A peer's entry is stale this long after `last_heard_at`. */
export const STALE_AFTER_MS = 150_000;

/**
 * Online characters in a system the map shows go on that system's card, in
 * topic order. Everyone else (offline, system unknown, or a system the map
 * doesn't show) goes in the character list.
 */
export function placePresence(
  entries: PresenceEntry[],
  shownSystems: Iterable<number>,
): { onCards: Map<number, PresenceEntry[]>; list: PresenceEntry[] } {
  const shown = new Set(shownSystems);
  const onCards = new Map<number, PresenceEntry[]>();
  const list: PresenceEntry[] = [];
  for (const e of entries) {
    if (e.online && e.system_id !== null && shown.has(e.system_id)) {
      const here = onCards.get(e.system_id) ?? [];
      here.push(e);
      onCards.set(e.system_id, here);
    } else {
      list.push(e);
    }
  }
  return { onCards, list };
}

/**
 * Whether `entry` may be out of date at `now` (UTC ms): ours when Rust says
 * so, a peer's when it hasn't been heard from for too long.
 */
export function isStale(entry: PresenceEntry, now: number): boolean {
  return entry.ours ? entry.stale : now - entry.last_heard_at >= STALE_AFTER_MS;
}

/** Why a stale entry is shown greyed out, such as "last heard 3 min ago". */
export function staleText(entry: PresenceEntry, now: number): string {
  if (entry.ours) return "may be out of date";
  const minutes = Math.max(0, Math.round((now - entry.last_heard_at) / 60_000));
  const ago = minutes < 120 ? `${minutes} min` : `${Math.round(minutes / 60)} h`;
  return `last heard ${ago} ago`;
}

/** The ship type and the ship's name, such as `Heron “Scout”`. */
export function shipText(entry: PresenceEntry): string {
  const name = entry.ship_name === null ? null : `“${entry.ship_name}”`;
  return [entry.ship_type_name, name].filter((s) => s !== null).join(" ");
}
