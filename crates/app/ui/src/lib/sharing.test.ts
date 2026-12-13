import { describe, expect, it } from "vitest";
import type { MapEntry } from "./bindings";
import {
  canJoin,
  mapRefusalText,
  peerCountText,
  peerStateText,
  refusalText,
  syncedText,
  torText,
} from "./sharing";

const NOW = 1_800_000_000_000;

function map(reachable: number, known: number): MapEntry {
  return {
    map_id: "00".repeat(16),
    name: "Chain",
    active: true,
    arrived: true,
    reachable_peers: reachable,
    known_peers: known,
    last_synced_at: null,
    refusal: null,
  };
}

describe("torText", () => {
  it("says how far bootstrapping has got", () => {
    expect(torText({ kind: "Bootstrapping", percent: 40 }, NOW)).toBe(
      "Connecting to Tor… 40 %",
    );
    expect(torText({ kind: "Ready" }, NOW)).toBe("Tor connected");
  });

  it("counts down to the next attempt after a failure", () => {
    expect(torText({ kind: "Failed", retrying_at: NOW + 12_400 }, NOW)).toBe(
      "Tor couldn't connect; retrying in 13 s",
    );
    expect(torText({ kind: "Failed", retrying_at: NOW - 1 }, NOW)).toBe(
      "Tor couldn't connect; retrying",
    );
  });
});

describe("peerStateText", () => {
  it("describes each state", () => {
    expect(peerStateText({ kind: "Connecting" }, NOW)).toBe("connecting");
    expect(peerStateText({ kind: "Connected" }, NOW)).toBe("connected");
    expect(
      peerStateText({ kind: "Unreachable", since: NOW - 10 * 60_000 }, NOW),
    ).toBe("unreachable since 10 min ago");
    expect(
      peerStateText(
        { kind: "Refused", reason: { kind: "OtherEpoch" } },
        NOW,
      ),
    ).toBe("refused: it is on another epoch of the map");
  });
});

describe("refusalText", () => {
  it("says why a peer won't sync", () => {
    expect(refusalText({ kind: "NotAMember" })).toBe(
      "it couldn't prove it is a member of the map",
    );
    expect(refusalText({ kind: "NewerEpoch" })).toBe("it is on a newer epoch of the map");
  });

  it("says why a gated map's peer refused this member's characters", () => {
    const ours = (gate: "NotAllowed" | "BadToken" | "Unverifiable") =>
      mapRefusalText({ kind: "OurCharactersRefused", gate });
    expect(ours("NotAllowed")).toBe(
      "A peer refused: none of your characters switched on for this map is in an allowed corporation or alliance.",
    );
    expect(ours("BadToken")).toBe(
      "A peer refused: it couldn't verify your characters' gate logins.",
    );
    expect(ours("Unverifiable")).toBe(
      "A peer refused: it couldn't check your characters with EVE's servers; trying again.",
    );
  });

  it("says why this member refused a gated map's peer", () => {
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "NotAllowed" })).toBe(
      "none of its characters is in an allowed corporation or alliance",
    );
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "BadToken" })).toBe(
      "its characters' gate logins didn't verify",
    );
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "Unverifiable" })).toBe(
      "its characters couldn't be checked with EVE's servers",
    );
  });

  it("makes a sentence for the map", () => {
    expect(mapRefusalText({ kind: "UnsupportedVersion" })).toBe(
      "A peer refused: it runs an incompatible version.",
    );
  });
});

describe("syncedText", () => {
  it("says when, or that it hasn't", () => {
    expect(syncedText(null, NOW)).toBe("not synced yet");
    expect(syncedText(NOW - 2 * 60_000, NOW)).toBe("synced 2 min ago");
  });
});

describe("peerCountText", () => {
  it("counts reachable of known peers", () => {
    expect(peerCountText(map(0, 0))).toBe("no peers yet");
    expect(peerCountText(map(1, 1))).toBe("1/1 peer");
    expect(peerCountText(map(1, 3))).toBe("1/3 peers");
  });
});

describe("canJoin", () => {
  it("needs some text", () => {
    expect(canJoin("  \n")).toBe(false);
    expect(canJoin("polarized:abc")).toBe(true);
  });
});
