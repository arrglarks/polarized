/**
 * Where characters are shown, from the `presence` topic. Rust says which
 * entries are stale (ADR 0008): ours when polling them fails, a peer's 150 s
 * after its last snapshot or as soon as its connection drops (#30). A stale
 * peer's entry shows its age from `last_heard_at`.
 */
import { agoText } from "./ago";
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

/** Why a stale entry is shown greyed out, such as "last heard 3 min ago". */
export function staleText(entry: PresenceEntry, now: number): string {
  if (entry.ours) return "may be out of date";
  return `last heard ${agoText(entry.last_heard_at, now)}`;
}

/** The ship type and the ship's name, such as `Heron “Scout”`. */
export function shipText(entry: PresenceEntry): string {
  const name = entry.ship_name === null ? null : `“${entry.ship_name}”`;
  return [entry.ship_type_name, name].filter((s) => s !== null).join(" ");
}
