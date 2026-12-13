import type {
  CharacterEntry,
  CharacterStatus,
  CheckVerdict,
  LoginPhase,
  MapEntry,
  MapSwitch,
  SwitchOutcome,
} from "./bindings";
import { verdictMark } from "./verdict";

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

/**
 * One map's switch for a character, ready to show. For a gated map, `check`
 * is Rust's last check of the character against its policy.
 */
export type SwitchRow = {
  mapId: string;
  name: string;
  on: boolean;
  gated: boolean;
  check: CheckVerdict | null;
};

/**
 * A character's switches named by map, in the map switcher's order. A switch
 * for a map the `maps` topic doesn't list yet is left out until it does.
 */
export function switchRows(switches: MapSwitch[], maps: MapEntry[]): SwitchRow[] {
  return maps.flatMap((map) => {
    const found = switches.find((s) => s.map_id === map.map_id);
    return found
      ? [{ mapId: map.map_id, name: map.name, on: found.on, gated: found.gated, check: found.check }]
      : [];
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

/**
 * Whether the character is switched on for a gated map but holds no gate
 * login (it was revoked, say), so it can't be shown to that map's peers.
 */
function needsGateLogin(character: CharacterEntry): boolean {
  return !character.gate_login && character.switches.some((s) => s.on && s.gated);
}

/**
 * Whether the Characters menu gets its ! badge: a character needs attention
 * or a gate login, or a gated map has no character switched on
 * (`gatedMapsWithoutCharacter`, from the `characters` topic).
 */
export function menuNeedsAttention(
  characters: CharacterEntry[],
  gatedMapsWithoutCharacter: string[],
): boolean {
  return (
    characters.some((c) => needsAttention(c.status) || needsGateLogin(c)) ||
    gatedMapsWithoutCharacter.length > 0
  );
}

/**
 * The row's red line for a character switched on for a gated map without a
 * gate login, or `null` when it doesn't need one.
 */
export function gateLoginExpiredText(character: CharacterEntry): string | null {
  return needsGateLogin(character) ? "Gate login expired: log in again" : null;
}

/** The red line for a gated map with no character switched on. */
export function gatedWithoutCharacterText(map: string): string {
  return `${map} is gated and none of your characters is switched on for it, so it can't sync.`;
}

/** A gated switch row's mark for the character's check against the policy. */
export function checkMark(check: CheckVerdict | null): string {
  return check === null ? "" : verdictMark(check);
}

/** What a character's status line adds when it holds a gate login. */
export function gateLoginText(gateLogin: boolean): string | null {
  return gateLogin ? "gate login ✓" : null;
}

/** Shown in the row while a gated switch-on is being checked. */
export function checkingText(character: string): string {
  return `Checking ${character}'s corp and alliance…`;
}

/** Shown in the row while the gate login is open in the browser. */
export const GATE_LOGIN_WAITING = "Finish the gate login in your browser…";

/**
 * What a gated switch row shows after `set_character_switch` answered: a
 * red `failure` line, the `gateLogin` box, or the `lastOff` question.
 */
export type SwitchNote = { kind: "failure" | "gateLogin" | "lastOff"; text: string };

/** The row's note for `outcome`, or `null` when there's nothing to show. */
export function switchNote(outcome: SwitchOutcome): SwitchNote | null {
  switch (outcome.kind) {
    case "Switched":
    case "NeedsConfirmation":
      return null;
    case "NotAllowed":
      return {
        kind: "failure",
        text: `${outcome.character} isn't in an allowed corp or alliance of ${outcome.map}.`,
      };
    case "Unverifiable":
      return {
        kind: "failure",
        text: `Can't check ${outcome.character}: the EVE servers are unreachable. Try again later.`,
      };
    case "NeedsGateLogin":
      return {
        kind: "gateLogin",
        text:
          `${outcome.character} passes. Members of ${outcome.map} check it themselves, ` +
          "so it needs a gate login: a second EVE login that proves who it is and grants no access.",
      };
    case "NeedsLastOffConfirmation":
      return {
        kind: "lastOff",
        text:
          `${outcome.character} is your last character on ${outcome.map}. ` +
          "Switching it off disconnects you: you keep your copy, but get no new updates.",
      };
  }
}
