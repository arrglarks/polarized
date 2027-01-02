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
import type { Health } from "./health";
import type { GroupValue, PanelGroup } from "./panelGroups";
import { verdictMark } from "./verdict";

/** From when on it is red that EVE's servers don't answer, not orange. Rust
 * asks again every minute, so that is after about five tries. */
const LONG_OUTAGE = 5 * 60_000;

type EsiError = Extract<CharacterStatus, { kind: "EsiError" }>;

/** How bad it is at `now` that EVE's servers don't answer. */
function outageHealth({ since }: EsiError, now: number): Health {
  const gone = now - since;
  return gone >= LONG_OUTAGE
    ? { level: "failed", text: `EVE servers not reached for ${Math.floor(gone / 60_000)} min` }
    : { level: "trouble", text: "EVE servers didn't answer" };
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
    case "EsiError": {
      const again = status.retry_at > now ? ` in ${inWords(status.retry_at, now)}` : "";
      return `${outageHealth(status, now).text}, trying again${again}`;
    }
    case "Offline":
      return "Offline";
  }
}

/**
 * How a character is at `now`, in a few words for the list, and how bad that
 * is.
 */
export function characterHealth(character: CharacterEntry, now: number): Health {
  const { status } = character;
  switch (status.kind) {
    case "TokenExpired":
      return { level: "failed", text: "Login expired" };
    case "EsiError": {
      const { level, text } = outageHealth(status, now);
      return { level, text: level === "failed" ? text : `${text}, trying again` };
    }
    default:
      if (character.needs_login_for_gating) return { level: "trouble", text: "Log in again" };
      return { level: "ok", text: status.kind === "Ok" ? "Logged in" : "Offline" };
  }
}

/**
 * The Characters button: red once EVE's servers have been gone for long or a
 * login has expired, orange while something else needs the user, green
 * otherwise. `gatedWithoutCharacter` is the `characters` topic's.
 */
export function charactersHealth(
  characters: CharacterEntry[],
  maps: MapEntry[],
  gatedWithoutCharacter: string[],
  now: number,
): Health {
  if (characters.length === 0) {
    return { level: maps.length > 0 ? "trouble" : "ok", text: "nobody is logged in" };
  }
  const failed: string[] = [];
  const trouble: string[] = [];

  // An outage hits every character: it is said once, by the one it hit first.
  const outages = characters.map((c) => c.status).filter((s) => s.kind === "EsiError");
  if (outages.length > 0) {
    const first = outages.reduce((a, b) => (b.since < a.since ? b : a));
    const { level, text } = outageHealth(first, now);
    if (level === "failed") failed.push(text);
    else trouble.push(`${text}, trying again`);
  }
  for (const c of characters) {
    if (c.status.kind === "TokenExpired") failed.push(`${c.name}: login expired`);
    else if (c.needs_login_for_gating) trouble.push(`${c.name}: log in again to sync gated maps`);
  }
  for (const map of mapsWithoutCharacter(characters, maps, gatedWithoutCharacter)) {
    trouble.push(`no character on for ${map.name}`);
  }

  const wrong = [...failed, ...trouble];
  return {
    level: failed.length > 0 ? "failed" : trouble.length > 0 ? "trouble" : "ok",
    text: wrong.length > 0 ? wrong.join(", ") : "everything is fine",
  };
}

/**
 * The maps that miss something with no character switched on: a gated one
 * can't sync, and the active one gets no jumps. With nobody logged in, the
 * latter goes without saying.
 */
export function mapsWithoutCharacter(
  characters: CharacterEntry[],
  maps: MapEntry[],
  gatedWithoutCharacter: string[],
): MapEntry[] {
  const isOn = (map: MapEntry) =>
    characters.some((c) => c.switches.some((s) => s.map_id === map.map_id && s.on));
  return maps.filter((map) =>
    map.gated
      ? gatedWithoutCharacter.includes(map.map_id)
      : map.active && characters.length > 0 && !isOn(map),
  );
}

/** What one of `mapsWithoutCharacter` misses. */
export function mapWithoutCharacterText({ name, gated }: MapEntry): string {
  return gated
    ? gatedWithoutCharacterText(name)
    : `None of your characters is switched on for ${name}, so their jumps aren't mapped there.`;
}

/** What is wrong with a gated map that has no character switched on. */
export function gatedWithoutCharacterText(map: string): string {
  return `${map} is gated and none of your characters is switched on for it, so it can't sync.`;
}

/** The menu's list: each character with its state and number of maps, or else
 * with what is wrong. `asking` are the IDs of those with a question that
 * waits until they show. */
export function characterGroups(
  characters: CharacterEntry[],
  now: number,
  asking: readonly string[] = [],
): PanelGroup<string>[] {
  return characters.map((c) => {
    const id = String(c.character_id);
    return { id, title: c.name, value: groupValue(c, now, asking.includes(id)) };
  });
}

function groupValue(character: CharacterEntry, now: number, asking: boolean): GroupValue {
  const { level, text } = characterHealth(character, now);
  if (asking && level !== "failed") return { text: "Needs an answer", trouble: true, mild: true };
  if (level === "trouble") return { text, trouble: true, mild: true };
  if (level === "failed") return { text, trouble: true };
  const on = character.switches.filter((s) => s.on).length;
  const maps = on === 0 ? "no maps" : on === 1 ? "1 map" : `${on} maps`;
  return { text: `${text}, ${maps}`, trouble: false };
}

/**
 * The character to show, by its group's ID, once the list goes from `before`
 * to `after`: still the `picked` one, or else the one that took its place,
 * which is the next or else the previous one (ADR 0016 rule 21). `""` if
 * there is none.
 */
export function pickedAfter(
  before: CharacterEntry[],
  after: CharacterEntry[],
  picked: string,
): string {
  const ids = (list: CharacterEntry[]) => list.map((c) => String(c.character_id));
  const [were, are] = [ids(before), ids(after)];
  const at = were.indexOf(picked);
  const order = [picked, ...were.slice(at + 1), ...were.slice(0, Math.max(at, 0)).reverse()];
  return order.find((id) => are.includes(id)) ?? are[0] ?? "";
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
 * A follow-up question on one of a character's switches (spec #316 §7): Rust's answer
 * to a switch that needs asking first, in the switch's place.
 */
export type SwitchQuestion = {
  kind: "share" | "login" | "lastOff";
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
    case "NeedsLogin":
      return {
        kind: "login",
        message: `Log in ${outcome.character} again?`,
        detail:
          `${outcome.character} passes. Members of ${outcome.map} check it themselves, ` +
          "but its EVE login is too old or has expired, so it can't prove who it is. " +
          "Logging in again fixes that.",
        verb: "Log in again",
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

/** The question "Log out…" asks in its place. */
export function logoutQuestion(character: string): { message: string; detail: string } {
  return {
    message: `Log out ${character}?`,
    detail: "You'll need to log in through EVE again to use it.",
  };
}

/**
 * The line for a character switched on for a gated map whose login can't
 * prove it to the map's members, or `null` when it can.
 */
export function gatingLoginText(character: CharacterEntry): string | null {
  return character.needs_login_for_gating ? "Log in again to sync gated maps" : null;
}

/** A gated switch row's mark for the character's check against the policy. */
export function checkMark(check: CheckVerdict | null): string {
  return check === null ? "" : verdictMark(check);
}

/** Shown in the row while a gated switch-on is being checked. */
export function checkingText(character: string): string {
  return `Checking ${character}'s corp and alliance…`;
}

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
