/**
 * The words of the bar over the map while a cascade removal is previewed
 * (#84 §6). Rust works out what goes; this only says it.
 */
import type { PastePreview, PresenceEntry, RemovalPreview } from "./bindings";

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * "Removing ABC-123 (to J150401) hides 5 systems and 6 connections", or
 * "… takes only the connection to J150401" when no system goes. Before an
 * end is kept (no home reached), it asks which. Correcting a founding
 * signature (spec #100 §8) reads "Pointing ABC-123 at ‹new› instead of
 * ‹old› …" or "Setting ABC-123 (to ‹old›) back to unknown …".
 */
export function removalHeadline(
  p: RemovalPreview,
  nameOf: (id: number) => string,
): string {
  if (p.keep && p.keep.kept === null) {
    const [a, b] = p.keep.ends.map(nameOf);
    return `Neither ${a} nor ${b} reaches a home: keep which end?`;
  }
  const to = nameOf(p.to);
  if (p.paste && !p.sig_id) {
    const what = `${plural(p.paste.going.length, "missing signature")} in ${nameOf(p.from)}`;
    if (p.systems.length > 0) {
      return `Removing ${what} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
    }
    const only = p.connections.length > 0 ? `, only ${plural(p.connections.length, "connection")}` : "";
    return `Removing ${what} takes no systems${only}`;
  }
  const what = p.sig_id ? `${p.sig_id} (to ${to})` : `${nameOf(p.from)} ↔ ${to}`;
  const doing = !p.repoint
    ? `Removing ${what}`
    : p.repoint.to === null
      ? `Setting ${what} back to unknown`
      : `Pointing ${p.sig_id} at ${p.repoint.to_name ?? nameOf(p.repoint.to)} instead of ${to}`;
  if (p.systems.length === 0) {
    return `${doing} takes only the connection to ${to}`;
  }
  return `${doing} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
}

/**
 * The paste offer's second button, when some missing signatures take no
 * systems and others do: "Only ABC-123, taking no systems" or "Only the 2
 * taking no systems". `null` when there is no such choice.
 */
export function sparingLabel(paste: PastePreview | null): string | null {
  const sparing = paste?.sparing;
  if (!sparing || sparing.length === 0) return null;
  const which = sparing.length === 1 ? `${sparing[0]},` : `the ${sparing.length}`;
  return `Only ${which} taking no systems`;
}

/** Pins the removal leaves alone, then characters inside what goes. */
export function removalNotes(
  p: RemovalPreview,
  nameOf: (id: number) => string,
  characters: PresenceEntry[],
): string[] {
  const gone = new Set(p.systems);
  return [
    ...p.lone_pins.map((id) => `${nameOf(id)} stays alone, pinned`),
    ...characters
      .filter((c) => c.system_id !== null && gone.has(c.system_id))
      .map((c) => `${c.name} is inside ${nameOf(c.system_id!)}`),
  ];
}
