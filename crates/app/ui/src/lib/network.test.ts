import { describe, expect, it } from "vitest";
import type { EveScoutFeed, KillFeed, KillFeedState, MapEntry, TorState } from "./bindings";
import { networkHealth } from "./network";

const NOW = 1_800_000_000_000;
const READY: TorState = { kind: "Ready" };
const CONNECTING: TorState = { kind: "Bootstrapping", percent: 40 };
const FAILED: TorState = { kind: "Failed", retrying_at: NOW };

const MAP: MapEntry = {
  map_id: "m1",
  name: "Home chain",
  active: true,
  arrived: true,
  reachable_peers: 2,
  known_peers: 3,
  last_synced_at: null,
  refusal: null,
  gated: false,
  may_rename: true,
};
const REFUSED: MapEntry = { ...MAP, refusal: { kind: "NewerEpoch" } };

const FRESH: EveScoutFeed = { state: { kind: "Fresh", fetched_at: NOW }, danger: false };
const CHECKING: EveScoutFeed = { state: { kind: "Checking" }, danger: false };
const DOWN: EveScoutFeed = {
  state: { kind: "NotReached", failure: { kind: "TimedOut" } },
  danger: true,
};

const kills = (state: KillFeedState, danger = false): KillFeed => ({ state, danger });
const READING = kills({ kind: "Reading", latest_at: null });
const notReached = (danger: boolean) =>
  kills({ kind: "NotReached", latest_at: null, failure: { kind: "TimedOut" }, retry_at: NOW }, danger);

/** The button with all well, but for `over`. */
function health(
  over: {
    tor?: TorState;
    map?: MapEntry | null;
    feed?: EveScoutFeed;
    importOn?: boolean;
    kills?: KillFeed | null;
  } = {},
) {
  const all = { tor: READY, map: MAP, feed: FRESH, importOn: true, kills: READING, ...over };
  return networkHealth(all.tor, all.map, all.feed, all.importOn, all.kills);
}

const GREEN = { level: "ok", connecting: false, text: "everything is running" };
const yellow = (text: string) => ({ level: "trouble", connecting: false, text });
const connecting = (text: string) => ({ level: "trouble", connecting: true, text });
const red = (text: string) => ({ level: "failed", connecting: false, text });

describe("the Network button is green", () => {
  it("while everything runs, with or without a map", () => {
    expect(health()).toEqual(GREEN);
    expect(health({ map: null, importOn: false, kills: kills({ kind: "NoMap" }) })).toEqual(GREEN);
  });

  it("with nobody else online, or no peers yet", () => {
    expect(health({ map: { ...MAP, reachable_peers: 0 } })).toEqual(GREEN);
    expect(health({ map: { ...MAP, reachable_peers: 0, known_peers: 0 } })).toEqual(GREEN);
  });

  it("whatever a feed that is switched off says", () => {
    expect(health({ feed: DOWN, importOn: false })).toEqual(GREEN);
    expect(health({ feed: CHECKING, importOn: false })).toEqual(GREEN);
    expect(health({ kills: kills({ kind: "Off" }) })).toEqual(GREEN);
  });

  it("while zKillboard's state hasn't arrived, or another member reads it", () => {
    expect(health({ kills: null })).toEqual(GREEN);
    expect(health({ kills: kills({ kind: "FromAnotherMember", latest_at: null }) })).toEqual(GREEN);
  });
});

describe("the Network button is yellow", () => {
  it("while something is still connecting", () => {
    expect(health({ tor: CONNECTING })).toEqual(connecting("connecting to Tor, 40 %"));
    expect(health({ map: { ...MAP, arrived: false } })).toEqual(
      connecting("waiting for the map to arrive"),
    );
    expect(health({ feed: CHECKING })).toEqual(connecting("checking EVE-Scout"));
    for (const state of [
      { kind: "CatchingUp", minutes_to_go: null },
      { kind: "NoNews", since: null, reads_at: NOW },
    ] as const) {
      expect(health({ kills: kills(state) })).toEqual(connecting("catching up with zKillboard"));
    }
  });

  it("while a peer won't sync, but not by what it said before Tor went", () => {
    const text = "a peer refused: it is on a newer epoch of the map";
    expect(health({ map: REFUSED })).toEqual(yellow(text));
    expect(health({ map: REFUSED, tor: CONNECTING })).toEqual(connecting("connecting to Tor, 40 %"));
  });

  it("without a gate token, which is no peer's doing", () => {
    const { level, text } = health({ map: { ...MAP, refusal: { kind: "NoGateToken" } } });
    expect(level).toBe("trouble");
    expect(text).toMatch(/^none of your characters/);
  });

  it("with no character switched on for a gated map", () => {
    expect(health({ kills: kills({ kind: "Paused" }) })).toEqual(
      yellow("no character is switched on for this gated map"),
    );
  });

  it("while zKillboard misses a request, before that is a danger", () => {
    expect(health({ kills: notReached(false) })).toEqual(
      yellow("zKillboard didn't answer, trying again"),
    );
  });

  it("as trouble rather than connecting when it is both", () => {
    expect(health({ map: REFUSED, feed: CHECKING })).toEqual(
      yellow("a peer refused: it is on a newer epoch of the map, checking EVE-Scout"),
    );
  });
});

describe("the Network button is red", () => {
  it("when Tor or a feed has failed", () => {
    expect(health({ tor: FAILED })).toEqual(red("Tor couldn't connect"));
    expect(health({ feed: DOWN })).toEqual(red("EVE-Scout not reached"));
    expect(health({ kills: notReached(true) })).toEqual(red("zKillboard not reached"));
  });

  it("and says everything that is wrong, the worst first", () => {
    expect(health({ tor: FAILED, feed: DOWN, kills: kills({ kind: "CatchingUp", minutes_to_go: 3 }) })).toEqual(
      red("Tor couldn't connect, EVE-Scout not reached, catching up with zKillboard"),
    );
  });
});
