/**
 * The Network button: green while every network service runs as it should,
 * yellow while something is in trouble or still connecting, red once
 * something has failed. The menu under it has the details.
 */
import type { EveScoutFeed, KillFeed, MapEntry, TorState } from "./bindings";
import { eveScoutDanger } from "./eveScout";
import { feedsTrouble } from "./feeds";
import { refusalText } from "./sharing";

export interface NetworkHealth {
  level: "ok" | "trouble" | "failed";
  /** Whether it is yellow only because something is still connecting. */
  connecting: boolean;
  /** Everything that isn't as it should be, worst first, for the button's
   * name and tooltip. */
  text: string;
}

/**
 * How everything the active `map` uses is running, `null` with no maps. What
 * is switched off doesn't count, nor do peers that aren't online. `kills` is
 * `null` until its state has arrived.
 */
export function networkHealth(
  tor: TorState,
  map: MapEntry | null,
  feed: EveScoutFeed,
  importOn: boolean,
  kills: KillFeed | null,
): NetworkHealth {
  // Without Tor, how the map stands with its peers is old news.
  const synced = tor.kind === "Ready" ? map : null;
  const feeds = feedsTrouble(eveScoutDanger(feed, importOn), kills);

  const failed: string[] = [];
  if (tor.kind === "Failed") failed.push("Tor couldn't connect");
  if (feeds) failed.push(feeds);

  const trouble: string[] = [];
  if (synced?.refusal) {
    const why = refusalText(synced.refusal);
    // Not a peer's doing, so not "a peer refused".
    trouble.push(synced.refusal.kind === "NoGateToken" ? why : `a peer refused: ${why}`);
  }
  if (kills && !kills.danger) {
    const { kind } = kills.state;
    if (kind === "Paused") trouble.push("no character is switched on for this gated map");
    if (kind === "NotReached" || kind === "Blocked") {
      trouble.push("zKillboard didn't answer, trying again");
    }
  }

  const connecting: string[] = [];
  if (tor.kind === "Bootstrapping") connecting.push(`connecting to Tor, ${tor.percent} %`);
  if (synced && !synced.arrived) connecting.push("waiting for the map to arrive");
  if (importOn && feed.state.kind === "Checking") connecting.push("checking EVE-Scout");
  if (kills?.state.kind === "NoNews" || kills?.state.kind === "CatchingUp") {
    connecting.push("catching up with zKillboard");
  }

  const wrong = [...failed, ...trouble, ...connecting];
  return {
    level: failed.length > 0 ? "failed" : wrong.length > 0 ? "trouble" : "ok",
    connecting: connecting.length > 0 && failed.length + trouble.length === 0,
    text: wrong.length > 0 ? wrong.join(", ") : "everything is running",
  };
}
