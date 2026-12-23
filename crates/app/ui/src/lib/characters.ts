import type {
  CharacterEntry,
  CharacterStatus,
  CheckVerdict,
  LoginPhase,
  MapEntry,
  MapSwitch,
  PresenceShown,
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
  /** What the map's other members see of the character (#401). */
  shown: PresenceShown;
};

/**
 * A character's switches named by map, in the map switcher's order. A switch
 * for a map the `maps` topic doesn't list yet is left out until it does.
 */
export function switchRows(switches: MapSwitch[], maps: MapEntry[]): SwitchRow[] {
  return maps.flatMap((map) => {
    const found = switches.find((s) => s.map_id === map.map_id);
    return found
      ? [
          {
            mapId: map.map_id,
            name: map.name,
            on: found.on,
            gated: found.gated,
            check: found.check,
            shown: found.presence_shown,
          },
        ]
      : [];
  });
}

/**
 * What a map's other members see of a character switched on there, such as
 * "Others see its location and ship". Whether it is online is always
 * shown, and its jumps are mapped whatever it hides.
 */
export function othersSeeText(shown: PresenceShown): string {
  const parts = [
    shown.location ? "location" : null,
    shown.ship !== "Hidden" ? "ship" : null,
    shown.ship === "WithName" ? "ship name" : null,
  ].filter((p) => p !== null);
  if (parts.length === 0) return "Others see only whether it is online";
  return `Others see its ${listInWords(parts)}`;
}

/** "A, B and C". */
function listInWords(names: string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/**
 * A follow-up question on a character's row (spec #316 §7): Rust's answer
 * to a switch that needs asking first, in the switch's place.
 */
export type SwitchQuestion = {
  kind: "share" | "gateLogin" | "lastOff";
  message: string;
  detail: string;
  verb: string;
  busyVerb?: string;
  danger: boolean;
};

/** The question to ask in the switch's place for `outcome`, or `null` when none. */
export function switchQuestion(outcome: SwitchOutcome): SwitchQuestion | null {
  switch (outcome.kind) {
    case "NeedsConfirmation":
      // It reveals something to peers that can't be taken back (rule 10d),
      // but takes nothing away, so its verb is plain.
      return {
        kind: "share",
        message: `Switch ${outcome.character} on in ${listInWords(outcome.maps)}?`,
        detail: "Anyone in two of these maps could tell they are yours. You're only asked this once.",
        verb: "Switch on",
        busyVerb: "Switching on…",
        danger: false,
      };
    case "NeedsGateLogin":
      return {
        kind: "gateLogin",
        message: `Log in ${outcome.character} for gating on ${outcome.map}?`,
        detail:
          `${outcome.character} passes. Members of ${outcome.map} check it themselves, ` +
          "so it needs a gate login: a second EVE login that proves who it is and grants no access.",
        verb: "Log in for gating",
        danger: false,
      };
    case "NeedsLastOffConfirmation":
      return {
        kind: "lastOff",
        message: `Switch ${outcome.character} off ${outcome.map}?`,
        detail:
          `It's your last character on ${outcome.map}. ` +
          "Switching it off disconnects you: you keep your copy, but get no new updates.",
        verb: "Switch off",
        busyVerb: "Switching off…",
        danger: true,
      };
    default:
      return null;
  }
}

/** The question "Log out…" asks on the character's row. */
export function logoutQuestion(character: string): { message: string; detail: string } {
  return {
    message: `Log out ${character}?`,
    detail: "You'll need to log in through EVE again to use it.",
  };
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
 * The red line a gated switch row shows after `set_character_switch`
 * refused it. A switch that needs asking first gets a `SwitchQuestion`.
 */
export type SwitchNote = { kind: "failure"; text: string };

/** The row's red line for `outcome`, or `null` when there's nothing to show. */
export function switchNote(outcome: SwitchOutcome): SwitchNote | null {
  switch (outcome.kind) {
    case "NotAllowed":
      return {
        kind: "failure",
        text: `${outcome.character} isn't in an allowed corp or alliance of ${outcome.map}.`,
      };
    case "Unverifiable":
      return {
        kind: "failure",
        text: `Can't check ${outcome.character}: the EVE servers gave no answer for it. Try again later.`,
      };
    case "NotOnAcl":
      return { kind: "failure", text: outcome.reason };
    default:
      return null;
  }
}
