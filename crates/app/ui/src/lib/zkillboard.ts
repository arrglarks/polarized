/**
 * Words for the Network menu's zKillboard section (spec #382 §10). Rust
 * decides the state, including when it is a danger; ages and waits are
 * worked out here against the 1 s clock.
 */
import { agoText, minutesText } from "./ago";
import { commands, type KillFeedState } from "./bindings";
import { failureText, opensWebsite } from "./feeds";

/** zKillboard's website, as the link shows it. Rust opens its own copy. */
export const ZKILLBOARD_WEBSITE = "https://zkillboard.com/";

/** A click on the link to it. */
export const openZkillboard = opensWebsite(() => commands.openZkillboard());

const NOBODY_ELSE = "No other member is sending kills either.";

/** How the map gets its kills, such as "reading, latest kill 1 min ago". */
export function killFeedText(state: KillFeedState, now: number): string {
  switch (state.kind) {
    case "NoMap":
      return "not read without a map";
    case "Paused":
      return "paused";
    case "FromAnotherMember":
      return withLatest("from another member", state.latest_at, now);
    case "NoNews":
      return state.since === null
        ? "no news yet"
        : `no news for ${minutesText(Math.max(1, Math.floor((now - state.since) / 60_000)))}`;
    case "CatchingUp":
      return state.minutes_to_go === null
        ? "catching up"
        : `catching up, ${minutesText(state.minutes_to_go)} to go`;
    case "Reading":
      return state.latest_at === null
        ? "reading, no recent kills"
        : withLatest("reading", state.latest_at, now);
    case "NotReached":
      return withLatest("not reached", state.latest_at, now);
    case "Blocked":
      return withLatest("blocked", state.latest_at, now);
    case "Off":
      return "off";
  }
}

/** What that means, or `null` if there is nothing to explain. */
export function killFeedHelp(state: KillFeedState, now: number): string | null {
  switch (state.kind) {
    case "NoMap":
      return null;
    case "Paused":
      return "No character is switched on for this map, so it gets no kills.";
    case "FromAnotherMember":
      return "Another member reads zKillboard's feed and passes the kills on.";
    case "NoNews": {
      const who = state.since === null
        ? "Nobody has sent kills yet."
        : "Nobody has sent kills for a while.";
      const minutes = Math.ceil((state.reads_at - now) / 60_000);
      return `${who} This computer starts reading within ${minutes <= 1 ? "a minute" : minutesText(minutes)}.`;
    }
    case "CatchingUp":
      return "Reading the last 3 hours of kills. Newer ones are still missing.";
    case "Reading":
      return "This computer reads zKillboard's feed for the map's other members.";
    case "NotReached":
      return `zKillboard not reached: ${failureText(state.failure)}. ${againText(state.retry_at, now)} ${NOBODY_ELSE}`;
    case "Blocked": {
      const why = state.asked
        ? "zKillboard asked this computer to wait."
        : "zKillboard refuses this computer's requests and doesn't say for how long.";
      return `${why} ${againText(state.until, now)} ${NOBODY_ELSE}`;
    }
    case "Off":
      return "Kills are off on this computer. Turn them on in Settings. Kills other members send are still passed on.";
  }
}

function withLatest(state: string, latest_at: number | null, now: number): string {
  return latest_at === null ? state : `${state}, latest kill ${agoText(latest_at, now)}`;
}

function againText(at: number, now: number): string {
  const seconds = Math.ceil((at - now) / 1000);
  if (seconds <= 0) return "Trying again now.";
  const wait = seconds < 60 ? `${seconds} s` : minutesText(Math.ceil(seconds / 60));
  return `Trying again in ${wait}.`;
}
