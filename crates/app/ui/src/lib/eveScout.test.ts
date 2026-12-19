import { describe, expect, it } from "vitest";
import type { EveScoutState } from "./bindings";
import {
  checkedText,
  eveScoutDanger,
  eveScoutHelp,
  eveScoutText,
  switchText,
} from "./eveScout";

const NOW = 1_800_000_000_000;
const MIN = 60_000;

describe("EVE-Scout in the Network menu", () => {
  it("is checking before the first fetch since launch", () => {
    const state: EveScoutState = { kind: "Checking" };
    expect(eveScoutText(state, NOW)).toBe("checking…");
  });

  it("shows how long ago the last good fetch was", () => {
    const state: EveScoutState = { kind: "Fresh", fetched_at: NOW - 3 * MIN };
    expect(eveScoutText(state, NOW)).toBe("checked 3 min ago");
    expect(eveScoutText({ kind: "Fresh", fetched_at: NOW - 10_000 }, NOW)).toBe(
      "checked just now",
    );
  });

  it("says not reached when the first fetch fails", () => {
    const state: EveScoutState = {
      kind: "NotReached",
      failure: { kind: "TimedOut" },
    };
    expect(eveScoutText(state, NOW)).toBe("not reached");
    expect(eveScoutHelp(state)).toBe(
      "EVE-Scout not reached: timed out. Other members may still be importing.",
    );
  });

  it("keeps the age after 2 missed polls, saying why", () => {
    const state: EveScoutState = {
      kind: "Stale",
      fetched_at: NOW - 16 * MIN,
      failure: { kind: "Junk" },
    };
    expect(eveScoutText(state, NOW)).toBe("checked 16 min ago");
    expect(eveScoutHelp(state)).toBe(
      "EVE-Scout not reached: returned junk. Other members may still be importing.",
    );
  });

  it("names each failure", () => {
    const help = (failure: Extract<EveScoutState, { kind: "Stale" }>["failure"]) =>
      eveScoutHelp({ kind: "NotReached", failure });
    expect(help({ kind: "Unreachable" })).toContain("couldn't connect");
    expect(help({ kind: "Status", code: 503 })).toContain("returned HTTP 503");
    expect(help({ kind: "Empty" })).toContain("returned an empty list");
  });

  it("is a danger when Rust says so", () => {
    const state: EveScoutState = { kind: "NotReached", failure: { kind: "TimedOut" } };
    expect(eveScoutDanger({ state, danger: true })).toBe(true);
    expect(eveScoutDanger({ state, danger: false })).toBe(false);
  });

  it("credits EVE-Scout while all is well", () => {
    expect(eveScoutHelp({ kind: "Fresh", fetched_at: NOW })).toBe(
      "Thera and Turnur connections from EVE-Scout's public feed.",
    );
  });
});

describe("EVE-Scout in the Network menu with no maps", () => {
  it("doesn't say it is checking, as nothing is fetched without a map", () => {
    expect(eveScoutText({ kind: "Checking" }, NOW, null)).toBe("not checked without a map");
    expect(eveScoutText({ kind: "Fresh", fetched_at: NOW - 3 * MIN }, NOW, null)).toBe(
      "checked 3 min ago",
    );
  });
});

describe("an import's Checked row", () => {
  it("is when this installation last fetched the feed", () => {
    expect(checkedText({ kind: "Fresh", fetched_at: NOW - 4 * MIN }, NOW)).toBe("4 min ago");
    expect(
      checkedText(
        { kind: "Stale", fetched_at: NOW - 20 * MIN, failure: { kind: "Junk" } },
        NOW,
      ),
    ).toBe("20 min ago");
  });

  it("says so before any good fetch since launch", () => {
    expect(checkedText({ kind: "Checking" }, NOW)).toBe("checking…");
    expect(checkedText({ kind: "NotReached", failure: { kind: "TimedOut" } }, NOW)).toBe(
      "not reached",
    );
  });
});

describe("EVE-Scout in the Network menu on a map with the import off", () => {
  const stale: EveScoutState = {
    kind: "Stale",
    fetched_at: NOW - 16 * MIN,
    failure: { kind: "Junk" },
  };

  it("reads off, with no age and never in danger", () => {
    expect(eveScoutText(stale, NOW, false)).toBe("off");
    expect(eveScoutDanger({ state: stale, danger: true }, false)).toBe(false);
    expect(eveScoutHelp(stale, false)).toBe(
      "The EVE-Scout import is off for this map. Turn it on in the Map menu.",
    );
  });
});

describe("the Map menu's import switch", () => {
  it("says when it last changed, with no character name", () => {
    expect(switchText({ on: false, changed_at: NOW - 2 * 60 * MIN }, NOW)).toBe(
      "Turned off 2 h ago",
    );
    expect(switchText({ on: true, changed_at: NOW - 5 * MIN }, NOW)).toBe(
      "Turned on 5 min ago",
    );
  });

  it("says nothing for a map nobody ever switched", () => {
    expect(switchText({ on: true, changed_at: null }, NOW)).toBe(null);
  });
});
