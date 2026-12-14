/**
 * Words for the header's EVE-Scout credit chip (spec #131 §12.4). Rust
 * decides the state, including when it is a danger; the age is worked out
 * here against the 1 s clock.
 */
import { agoText } from "./ago";
import type { EveScoutState, FeedFailure } from "./bindings";

/** The chip's text, such as "EVE-Scout · 3 min ago". */
export function eveScoutText(state: EveScoutState, now: number): string {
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

/** Whether the chip shows in `--danger`. */
export function eveScoutDanger(state: EveScoutState): boolean {
  return state.kind === "NotReached" || state.kind === "Stale";
}

/** The chip's tooltip: the credit, or why the feed isn't reached. */
export function eveScoutHelp(state: EveScoutState): string {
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
