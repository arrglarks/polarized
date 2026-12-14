/**
 * Words for the header's EVE-Scout credit chip (spec #131 §12.4). Rust
 * decides the state, including when it is a danger; the age is worked out
 * here against the 1 s clock.
 */
import { agoText } from "./ago";
import type { EveScoutImport, EveScoutState, FeedFailure } from "./bindings";

/**
 * The chip's text, such as "EVE-Scout · 3 min ago". On a map with the
 * import off (`importOn` false) it reads "EVE-Scout · off", with no age.
 */
export function eveScoutText(state: EveScoutState, now: number, importOn = true): string {
  if (!importOn) return "EVE-Scout · off";
  switch (state.kind) {
    case "Checking":
      return "EVE-Scout · checking…";
    case "NotReached":
      return "EVE-Scout · not reached";
    case "Fresh":
    case "Stale":
      return `EVE-Scout · ${agoText(state.fetched_at, now)}`;
  }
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

/** Whether the chip shows in `--danger`: never on a map with the import off. */
export function eveScoutDanger(state: EveScoutState, importOn = true): boolean {
  if (!importOn) return false;
  return state.kind === "NotReached" || state.kind === "Stale";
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
