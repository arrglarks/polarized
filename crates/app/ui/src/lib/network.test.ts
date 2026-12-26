import { describe, expect, it } from "vitest";
import type { MapEntry, TorState } from "./bindings";
import { networkStatus } from "./network";

const READY: TorState = { kind: "Ready" };
const CONNECTING: TorState = { kind: "Bootstrapping", percent: 40 };
const FAILED: TorState = { kind: "Failed", retrying_at: 1_800_000_000_000 };

function entry(over: Partial<MapEntry> = {}): MapEntry {
  return {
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
    ...over,
  };
}

const REFUSED = entry({ refusal: { kind: "NewerEpoch" }, gated: true });

describe("the Network button", () => {
  it("says Tor is offline before anything else, as trouble", () => {
    const status = { text: "Tor offline", trouble: true, gated: false };
    expect(networkStatus(FAILED, REFUSED)).toEqual(status);
    expect(networkStatus(FAILED, null)).toEqual(status);
  });

  it("says how far Tor has got while it connects, before a refusal", () => {
    const status = { text: "Tor 40 %", trouble: false, gated: false };
    expect(networkStatus(CONNECTING, REFUSED)).toEqual(status);
    expect(networkStatus(CONNECTING, null)).toEqual(status);
  });

  it("shows a refusal as the peer count in trouble", () => {
    expect(networkStatus(READY, REFUSED)).toEqual({
      text: "2/3 peers",
      trouble: true,
      gated: true,
    });
    expect(networkStatus(READY, entry({ refusal: { kind: "NoGateToken" } })).trouble).toBe(true);
  });

  it("otherwise shows the peer count, marked on a gated map", () => {
    expect(networkStatus(READY, entry())).toEqual({
      text: "2/3 peers",
      trouble: false,
      gated: false,
    });
    expect(networkStatus(READY, entry({ known_peers: 0, reachable_peers: 0, gated: true }))).toEqual({
      text: "no peers yet",
      trouble: false,
      gated: true,
    });
  });

  it("says Tor is connected with no maps", () => {
    expect(networkStatus(READY, null)).toEqual({
      text: "Tor connected",
      trouble: false,
      gated: false,
    });
  });
});
