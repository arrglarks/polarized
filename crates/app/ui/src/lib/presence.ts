/**
 * Where characters are shown, from the `presence` topic. Rust says which
 * entries are stale (ADR 0008): ours when polling them fails, a peer's 150 s
 * after its last snapshot or as soon as its connection drops (#30). A stale
 * peer's entry shows its age from `last_heard_at`.
 */
import type { PresenceEntry } from "./bindings";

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

/** Whether `entry` may be out of date, as Rust says. */
export function isStale(entry: PresenceEntry): boolean {
  return entry.stale;
}

/** Why a stale entry is shown greyed out, such as "last heard 3 min ago". */
export function staleText(entry: PresenceEntry, now: number): string {
  if (entry.ours) return "may be out of date";
  return `last heard ${staleAge(entry, now)}`;
}

/** How long ago a peer's entry was last heard from, such as "3 min ago". */
export function staleAge(entry: PresenceEntry, now: number): string {
  const minutes = Math.max(0, Math.round((now - entry.last_heard_at) / 60_000));
  if (minutes === 0) return "just now";
  return minutes < 120 ? `${minutes} min ago` : `${Math.round(minutes / 60)} h ago`;
}

/** The ship type and the ship's name, such as `Heron “Scout”`. */
export function shipText(entry: PresenceEntry): string {
  const name = entry.ship_name === null ? null : `“${entry.ship_name}”`;
  return [entry.ship_type_name, name].filter((s) => s !== null).join(" ");
}
