import { describe, expect, it } from "vitest";
import type { EveScoutState } from "./bindings";
import { checkedText, eveScoutDanger, eveScoutHelp, eveScoutText } from "./eveScout";

const NOW = 1_800_000_000_000;
const MIN = 60_000;

describe("the EVE-Scout chip", () => {
  it("is checking before the first fetch since launch", () => {
    const state: EveScoutState = { kind: "Checking" };
    expect(eveScoutText(state, NOW)).toBe("EVE-Scout · checking…");
    expect(eveScoutDanger(state)).toBe(false);
  });

  it("shows how long ago the last good fetch was", () => {
    const state: EveScoutState = { kind: "Fresh", fetched_at: NOW - 3 * MIN };
    expect(eveScoutText(state, NOW)).toBe("EVE-Scout · 3 min ago");
    expect(eveScoutText({ kind: "Fresh", fetched_at: NOW - 10_000 }, NOW)).toBe(
      "EVE-Scout · just now",
    );
    expect(eveScoutDanger(state)).toBe(false);
  });

  it("is a danger when the first fetch fails", () => {
    const state: EveScoutState = {
      kind: "NotReached",
      failure: { kind: "TimedOut" },
    };
    expect(eveScoutText(state, NOW)).toBe("EVE-Scout · not reached");
    expect(eveScoutDanger(state)).toBe(true);
    expect(eveScoutHelp(state)).toBe(
      "EVE-Scout not reached: timed out. Other members may still be importing.",
    );
  });

  it("keeps the age but turns danger after 2 missed polls, saying why", () => {
    const state: EveScoutState = {
      kind: "Stale",
      fetched_at: NOW - 16 * MIN,
      failure: { kind: "Junk" },
    };
    expect(eveScoutText(state, NOW)).toBe("EVE-Scout · 16 min ago");
    expect(eveScoutDanger(state)).toBe(true);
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

  it("credits EVE-Scout while all is well", () => {
    expect(eveScoutHelp({ kind: "Fresh", fetched_at: NOW })).toBe(
      "Thera and Turnur connections from EVE-Scout's public feed.",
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
