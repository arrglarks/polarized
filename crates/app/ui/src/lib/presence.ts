/**
 * Where characters are shown, from the `presence` topic. Rust pushes it only
 * when it changes, so ageing happens here: an entry not heard from for
 * 150 s is stale (#30), for our own characters and peers' alike.
 */
import type { PresenceEntry } from "./bindings";

/** An entry is stale this long after `last_heard_at`. */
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

/** Whether `entry` hasn't been heard from for too long, at `now` (UTC ms). */
export function isStale(entry: PresenceEntry, now: number): boolean {
  return now - entry.last_heard_at >= STALE_AFTER_MS;
}

/** "last heard 3 min ago", for a stale entry. */
export function heardText(entry: PresenceEntry, now: number): string {
  const minutes = Math.max(0, Math.round((now - entry.last_heard_at) / 60_000));
  const ago = minutes < 120 ? `${minutes} min` : `${Math.round(minutes / 60)} h`;
  return `last heard ${ago} ago`;
}

/** The ship type and the ship's name, such as `Heron “Scout”`. */
export function shipText(entry: PresenceEntry): string {
  const name = entry.ship_name === null ? null : `“${entry.ship_name}”`;
  return [entry.ship_type_name, name].filter((s) => s !== null).join(" ");
}
