/**
 * Words for the Network menu's EVE-Scout section (spec #131 §12.4). Rust
 * decides the state, including when it is a danger; the age is worked out
 * here against the 1 s clock.
 */
import { agoText } from "./ago";
import {
  commands,
  type EveScoutFeed,
  type EveScoutImport,
  type EveScoutState,
  type FeedFailure,
} from "./bindings";

/**
 * Whether the app shows EVE-Scout's dog logo (spec #131 §12.1) on hub cards,
 * on group cards and in the Network menu. Off for now: text badges stand in
 * for it temporarily. Set it to `true` to bring the logos back.
 * See https://github.com/arrglarks/polarized/issues/378.
 */
export const SHOW_EVE_SCOUT_LOGO: boolean = false;

/** EVE-Scout's website, as the links show it. Rust opens its own copy. */
export const EVE_SCOUT_WEBSITE = "https://eve-scout.com/#/";

/**
 * A click on a link to EVE-Scout's website: opens it in the system's
 * default browser. The webview won't follow the link itself (#283).
 */
export async function openEveScout(event: MouseEvent, onError: (e: unknown) => void) {
  event.preventDefault();
  try {
    await commands.openEveScout();
  } catch (e) {
    onError(e);
  }
}

/**
 * How fresh the feed is, such as "checked 3 min ago". On a map with the
 * import off (`importOn` false) it reads "off", with no age. With no maps
 * (`importOn` null) nothing is fetched.
 */
export function eveScoutText(
  state: EveScoutState,
  now: number,
  importOn: boolean | null = true,
): string {
  if (importOn === false) return "off";
  if (importOn === null && state.kind === "Checking") return "not checked without a map";
  const text = checkedText(state, now);
  return state.kind === "Fresh" || state.kind === "Stale" ? `checked ${text}` : text;
}

/**
 * The "Checked" row of an imported connection's panel (spec #131 §12.7):
 * when this installation last fetched the feed.
 */
export function checkedText(state: EveScoutState, now: number): string {
  switch (state.kind) {
    case "Checking":
      return "checking…";
    case "NotReached":
      return "not reached";
    case "Fresh":
    case "Stale":
      return agoText(state.fetched_at, now);
  }
}

/**
 * Whether the feed needs attention, as Rust says: never on a map with the
 * import off, where it reads "off".
 */
export function eveScoutDanger(feed: EveScoutFeed, importOn = true): boolean {
  return importOn && feed.danger;
}

/** What the feed is, or why it isn't reached. */
export function eveScoutHelp(state: EveScoutState, importOn = true): string {
  if (!importOn) {
    return "The EVE-Scout import is off for this map. Turn it on in the Map menu.";
  }
  switch (state.kind) {
    case "NotReached":
    case "Stale":
      return `EVE-Scout not reached: ${failureText(state.failure)}. Other members may still be importing.`;
    case "Checking":
    case "Fresh":
      return "Thera and Turnur connections from EVE-Scout's public feed.";
  }
}

/** Why a request to a feed failed, EVE-Scout's or zKillboard's. */
export function failureText(failure: FeedFailure): string {
  switch (failure.kind) {
    case "TimedOut":
      return "timed out";
    case "Unreachable":
      return "couldn't connect";
    case "Status":
      return `returned HTTP ${failure.code}`;
    case "Junk":
      return "returned junk";
    case "Empty":
      return "returned an empty list";
  }
}

/**
 * When the Map menu's "Import EVE-Scout connections" switch last changed,
 * such as "Turned off 2 h ago" (spec #131 §12.6), with no character name;
 * `null` for a map nobody ever switched.
 */
export function switchText(sw: EveScoutImport, now: number): string | null {
  if (sw.changed_at === null) return null;
  return `Turned ${sw.on ? "on" : "off"} ${agoText(sw.changed_at, now)}`;
}
