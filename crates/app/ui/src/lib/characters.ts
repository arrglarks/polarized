import type { CharacterStatus, LoginPhase, MapEntry, MapSwitch } from "./bindings";

/** Whether the status is trouble the user should see without looking. */
export function needsAttention(status: CharacterStatus): boolean {
  return status.kind === "TokenExpired" || status.kind === "EsiError";
}

/** How long until `at`, roughly, for "retrying in …". */
function inWords(at: number, now: number): string {
  const seconds = Math.max(0, Math.round((at - now) / 1000));
  if (seconds < 60) return seconds <= 1 ? "a moment" : `${seconds} s`;
  const minutes = Math.round(seconds / 60);
  return minutes === 1 ? "1 min" : `${minutes} min`;
}

/** A short description of a character's status, at time `now` (UTC ms). */
export function statusText(status: CharacterStatus, now: number): string {
  switch (status.kind) {
    case "Ok":
      return "Logged in";
    case "TokenExpired":
      return "Login expired: log in again";
    case "EsiError":
      return status.retry_at > now
        ? `EVE servers unreachable, retrying in ${inWords(status.retry_at, now)}`
        : "EVE servers unreachable, retrying";
    case "Offline":
      return "Offline";
  }
}

/**
 * The login button's label and the hint under it, for the login in progress
 * (`null` when none is running).
 */
export function loginText(phase: LoginPhase | null): { button: string; hint: string | null } {
  switch (phase) {
    case null:
      return { button: "Log in a character", hint: null };
    case "WaitingForBrowser":
      return { button: "Waiting for the browser…", hint: "Finish the login in your browser." };
    case "SavingToKeychain":
      return {
        button: "Saving to your keychain…",
        hint: "Check for a keychain prompt; it may be behind other windows.",
      };
  }
}

/** One map's switch for a character, ready to show. */
export type SwitchRow = { mapId: string; name: string; on: boolean };

/**
 * A character's switches named by map, in the map switcher's order. A switch
 * for a map the `maps` topic doesn't list yet is left out until it does.
 */
export function switchRows(switches: MapSwitch[], maps: MapEntry[]): SwitchRow[] {
  return maps.flatMap((map) => {
    const found = switches.find((s) => s.map_id === map.map_id);
    return found ? [{ mapId: map.map_id, name: map.name, on: found.on }] : [];
  });
}

/** "A, B and C". */
function listInWords(names: string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/**
 * The one-time question asked before a character is switched on in a second
 * map, making it a shared character.
 */
export function sharedCharacterQuestion(character: string, maps: string[]): string {
  return (
    `Switch ${character} on in ${listInWords(maps)}? Anyone in two of these maps ` +
    "could tell they are yours. You're only asked this once."
  );
}
