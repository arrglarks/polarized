// zKillboard's recent kills on the map (spec #382 §7). Rust says which
// systems had any, how many and when the latest was (the `kills` topic); how
// old that is counts up here, on the 1 s clock.
import type { Kills, MapId, SystemKills } from "./bindings";

/** What a card's strip shows: a system's kills, or a folded group's total. */
export type CardKills = Pick<SystemKills, "count" | "latest_at">;

const MINUTE = 60_000;

/** The kills of `mapId`'s systems, by system ID; empty while `kills` is another map's. */
export function killsBySystem(kills: Kills | null, mapId: MapId): Map<number, SystemKills> {
  const systems = kills?.map_id === mapId ? kills.systems : [];
  return new Map(systems.map((s) => [s.system_id, s]));
}

/** The kills of all of `systems` together, or `null` if they had none. */
export function totalKills(
  bySystem: ReadonlyMap<number, SystemKills>,
  systems: number[],
): CardKills | null {
  const found = systems.flatMap((id) => bySystem.get(id) ?? []);
  if (found.length === 0) return null;
  return {
    count: found.reduce((sum, s) => sum + s.count, 0),
    latest_at: Math.max(...found.map((s) => s.latest_at)),
  };
}

function minutesSince(at: number, now: number): number {
  return Math.max(0, Math.floor((now - at) / MINUTE));
}

/** How old a kill at `at` is, as short as the strip needs: "24m", "1h11". */
export function stripAge(at: number, now: number): string {
  const m = minutesSince(at, now);
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`;
}

/** How fresh the latest kill is, which gives the strip its colour. */
export function heat(at: number, now: number): "hot" | "warm" | "cold" {
  const m = minutesSince(at, now);
  return m < 15 ? "hot" : m < 60 ? "warm" : "cold";
}

/** The strip in full, for its tooltip. */
export function stripTitle({ count, latest_at }: CardKills, now: number): string {
  const kills = count === 1 ? "1 kill" : `${count} kills`;
  const latest = count === 1 ? "" : "the latest ";
  return `${kills} in the last 3 hours, ${latest}${agoInFull(latest_at, now)} (zKillboard)`;
}

function agoInFull(at: number, now: number): string {
  const m = minutesSince(at, now);
  if (m < 1) return "less than a minute ago";
  if (m < 60) return `${m} min ago`;
  const rest = m % 60;
  return `${Math.floor(m / 60)} h${rest === 0 ? "" : ` ${rest} min`} ago`;
}
