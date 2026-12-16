/**
 * Words for the header's EVE-Scout credit chip (spec #131 §12.4). Rust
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
 * The chip's text, such as "EVE-Scout · 3 min ago". On a map with the
 * import off (`importOn` false) it reads "EVE-Scout · off", with no age.
 */
export function eveScoutText(state: EveScoutState, now: number, importOn = true): string {
  return `EVE-Scout · ${importOn ? checkedText(state, now) : "off"}`;
}

/**
 * The "Checked" row of an imported connection's panel (spec #131 §12.7):
 * when this installation last fetched the feed. Local, like the chip.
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
 * Whether the chip shows in `--danger`, as Rust says: never on a map with
 * the import off, where it reads "off".
 */
export function eveScoutDanger(feed: EveScoutFeed, importOn = true): boolean {
  return importOn && feed.danger;
}

/** The chip's tooltip: the credit, or why the feed isn't reached. */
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

function failureText(failure: FeedFailure): string {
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
