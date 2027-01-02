// PROTOTYPE, throwaway: what colour the Characters button has, and why. Its
// shape is `networkHealth`'s, so that the two buttons can look alike.
import type { CharacterEntry, CharacterStatus, MapEntry } from "../lib/bindings";
import { params } from "./params.svelte";

export type Level = "ok" | "trouble" | "failed";

/** How long EVE's servers may be gone before it is red. Rust asks again every
 * minute, so that is about five tries. */
export const LONG = 5 * 60_000;

/** Since when the servers haven't answered for a character. PROTOTYPE: the
 * fake adds it; Rust's topic has only `retry_at`. */
export type EsiError = Extract<CharacterStatus, { kind: "EsiError" }> & { since: number };
const downFor = (s: CharacterStatus, now: number) => now - (s as EsiError).since;

export const minutes = (ms: number) => `${Math.max(1, Math.round(ms / 60_000))} min`;

/** A character's state in a few words, and how bad it is. */
export function characterHealth(c: CharacterEntry, now: number): { level: Level; text: string } {
  switch (c.status.kind) {
    case "TokenExpired":
      return { level: params.expired, text: "Login expired" };
    case "EsiError": {
      const down = downFor(c.status, now);
      return down >= LONG
        ? { level: "failed", text: `EVE servers not reached for ${minutes(down)}` }
        : { level: "trouble", text: "EVE servers didn't answer, trying again" };
    }
    default:
      if (c.needs_login_for_gating) return { level: "trouble", text: "Log in again" };
      return { level: "ok", text: c.status.kind === "Ok" ? "Logged in" : "Offline" };
  }
}

/** The maps with no character on that count as a problem. */
export function unusedMaps(list: CharacterEntry[], maps: MapEntry[]): MapEntry[] {
  return maps.filter(
    (m) =>
      (params.unused === "any" || (params.unused === "active" ? m.active || m.gated : m.gated)) &&
      !list.some((c) => c.switches.some((s) => s.map_id === m.map_id && s.on)),
  );
}

export function unusedText(m: MapEntry): string {
  return m.gated
    ? `None of your characters is switched on for ${m.name}, so it can't sync.`
    : `None of your characters is switched on for ${m.name}, so no jumps are mapped into it.`;
}

export function charactersHealth(
  list: CharacterEntry[],
  maps: MapEntry[],
  now: number,
): { level: Level; text: string } {
  const found: { level: Level; text: string }[] = [];
  // An outage hits every character: said once, by the longest.
  const down = list.filter((c) => c.status.kind === "EsiError");
  down.sort((a, b) => downFor(b.status, now) - downFor(a.status, now));
  if (down.length > 0) found.push(characterHealth(down[0], now));
  for (const c of list) {
    const { level, text } = characterHealth(c, now);
    if (c.status.kind !== "EsiError" && level !== "ok") found.push({ level, text: `${c.name}: ${text}` });
  }
  if (list.length === 0) found.push({ level: maps.length > 0 ? "trouble" : "ok", text: "nobody logged in" });
  else for (const m of unusedMaps(list, maps)) found.push({ level: "trouble", text: `no character on for ${m.name}` });

  const wrong = [...found.filter((f) => f.level === "failed"), ...found.filter((f) => f.level !== "failed")];
  return {
    level: wrong.some((f) => f.level === "failed") ? "failed" : wrong.some((f) => f.level === "trouble") ? "trouble" : "ok",
    text: wrong.length > 0 ? wrong.map((f) => f.text).join(", ") : `all ${list.length} are fine`,
  };
}
