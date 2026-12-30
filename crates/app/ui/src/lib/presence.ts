/**
 * Where characters are shown, from the `presence` topic. Rust says which
 * entries are stale (ADR 0008): ours when polling them fails, a peer's 150 s
 * after its last report or as soon as its connection drops (#30, ADR 0022). A stale
 * peer's entry shows its age from `last_heard_at`.
 */
import { agoText } from "./ago";
import type { OfflineCharacter, Presence, PresenceEntry } from "./bindings";

/** An offline character, with its entry in the topic's `characters` if it
 * has one: that says whether it is stale. */
export type OfflineLine = OfflineCharacter & { reported: PresenceEntry | null };

/**
 * Online characters in a system the map shows go on that system's card, in
 * topic order. `online` and `offline` are everyone in the map, on a card or
 * not: what the toolbar counts. A stale character is where it last said.
 */
export function placePresence(
  presence: Presence | null,
  shownSystems: Iterable<number>,
): { onCards: Map<number, PresenceEntry[]>; online: PresenceEntry[]; offline: OfflineLine[] } {
  const shown = new Set(shownSystems);
  const onCards = new Map<number, PresenceEntry[]>();
  const characters = presence?.characters ?? [];
  const online = characters.filter((e) => e.online);
  for (const e of online) {
    if (e.system_id !== null && shown.has(e.system_id)) {
      const here = onCards.get(e.system_id) ?? [];
      here.push(e);
      onCards.set(e.system_id, here);
    }
  }
  const reported = new Map(characters.map((e) => [e.character_id, e]));
  const offline = (presence?.offline ?? []).map((c) => ({
    ...c,
    reported: reported.get(c.character_id) ?? null,
  }));
  return { onCards, online, offline };
}

/** When an offline character joined the map, and when this machine last saw
 * it online, as far as either is known. */
export function offlineText(character: OfflineCharacter, now: number): string {
  const { joined_at, last_seen_at } = character;
  return [
    joined_at === null ? null : `joined ${new Date(joined_at).toLocaleDateString()}`,
    last_seen_at === null ? null : `last seen ${agoText(last_seen_at, now)}`,
  ]
    .filter((s) => s !== null)
    .join(", ");
}

/** Why a stale entry is shown greyed out, such as "last heard 3 min ago". */
export function staleText(entry: PresenceEntry, now: number): string {
  if (entry.ours) return "may be out of date";
  return `last heard ${agoText(entry.last_heard_at, now)}`;
}

/** Where a character is, such as `J123555`: empty while not known yet, and
 * "location hidden" when its member doesn't show it in this map (#401). */
export function whereText(entry: PresenceEntry): string {
  if (entry.location_hidden) return "location hidden";
  return entry.system_name ?? "";
}

/** The ship type and the ship's name, such as `Heron “Scout”`, or "ship
 * hidden" when its member doesn't show it in this map. */
export function shipText(entry: PresenceEntry): string {
  if (entry.ship_hidden) return "ship hidden";
  const name = entry.ship_name === null ? null : `“${entry.ship_name}”`;
  return [entry.ship_type_name, name].filter((s) => s !== null).join(" ");
}
