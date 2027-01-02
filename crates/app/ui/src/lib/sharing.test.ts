import { describe, expect, it } from "vitest";
import type { GateCharacterLine, MapEntry } from "./bindings";
import {
  affiliationText,
  alreadyInText,
  canJoin,
  gateStandingText,
  mapRefusalText,
  peerCountText,
  peerStateText,
  refusalText,
  shownAsText,
  syncedText,
  torText,
  waitingTroubleText,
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
    gated: false,
    may_rename: true,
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
    expect(peerStateText({ kind: "OnlineIndirect" }, NOW)).toBe("online, not directly connected");
    expect(peerStateText({ kind: "NotOnline" }, NOW)).toBe("not online");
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
    const ours = (gate: "NotAllowed" | "BadToken" | "Unverifiable" | "NotAdmitted") =>
      mapRefusalText({ kind: "OurCharactersRefused", gate });
    expect(ours("NotAllowed")).toBe(
      "A peer refused: none of your characters switched on for this map is in an allowed corporation or alliance.",
    );
    expect(ours("BadToken")).toBe(
      "A peer refused: it couldn't verify your characters; it may need to update Polarized.",
    );
    expect(ours("Unverifiable")).toBe(
      "A peer refused: it couldn't check your characters with EVE's servers; trying again.",
    );
    expect(ours("NotAdmitted")).toBe(
      "A peer refused: none of your characters switched on for this map is on its ACL.",
    );
  });

  it("says why this member refused a gated map's peer", () => {
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "NotAllowed" })).toBe(
      "none of its characters is in an allowed corporation or alliance",
    );
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "BadToken" })).toBe(
      "its characters couldn't be verified",
    );
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "Unverifiable" })).toBe(
      "its characters couldn't be checked with EVE's servers",
    );
    expect(refusalText({ kind: "TheirCharactersRefused", gate: "NotAdmitted" })).toBe(
      "none of its characters is on the map's ACL",
    );
  });

  it("blames this member's own logins, not a peer, when it had no token to show", () => {
    expect(mapRefusalText({ kind: "NoGateToken" })).toBe(
      "None of your characters switched on for this map could get a gate token from EVE's login server; trying again.",
    );
    expect(peerStateText({ kind: "Refused", reason: { kind: "NoGateToken" } }, NOW)).toBe(
      "not synced: none of your characters switched on for this map could get a gate token from EVE's login server; trying again",
    );
  });

  it("makes a sentence for the map", () => {
    expect(mapRefusalText({ kind: "UnsupportedVersion", peer: "OtherKind" })).toBe(
      "A peer refused: it runs an incompatible version.",
    );
  });

  it("says which side has to update when a peer runs another version", () => {
    expect(mapRefusalText({ kind: "UnsupportedVersion", peer: "Older" })).toBe(
      "A peer refused: it runs an older version of Polarized.",
    );
    expect(mapRefusalText({ kind: "UnsupportedVersion", peer: "Newer" })).toBe(
      "A peer refused: it runs a newer version of Polarized: update to sync with it.",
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

describe("alreadyInText", () => {
  it("says that the invite only adds its addresses", () => {
    expect(alreadyInText("Chain")).toBe(
      "You're already in Chain. This only adds the invite's addresses.",
    );
  });
});

const MIN = 60_000;
const HOUR = 60 * MIN;

describe("a gated map's peers", () => {
  it("says when a dropped peer is tried again", () => {
    expect(peerStateText({ kind: "Dropped", retry_at: NOW + 60 * MIN }, NOW)).toBe(
      "dropped: no character allowed, tried again in 60 min",
    );
    expect(peerStateText({ kind: "Dropped", retry_at: NOW + 59_500 }, NOW)).toBe(
      "dropped: no character allowed, tried again in 1 min",
    );
    expect(peerStateText({ kind: "Dropped", retry_at: NOW - 1 }, NOW)).toBe(
      "dropped: no character allowed, trying again",
    );
  });

  it("words where each gate character stands", () => {
    expect(
      gateStandingText({ kind: "Passes", checked_at: NOW - 12 * MIN }, NOW),
    ).toBe("passes · checked 12 min ago");
    expect(
      gateStandingText(
        { kind: "Grace", checked_at: NOW - 3 * HOUR, until: NOW + 21 * HOUR },
        NOW,
      ),
    ).toBe("ESI unreachable, passing on the check from 3 h ago, 21 h left");
    expect(gateStandingText({ kind: "NotAllowed" }, NOW)).toBe("not allowed");
    expect(gateStandingText({ kind: "NotAdmitted" }, NOW)).toBe("not on the ACL");
    expect(gateStandingText({ kind: "Unverifiable" }, NOW)).toBe(
      "can't be checked: ESI unreachable",
    );
  });

  it("shows a character's corp and alliance, or their IDs until ESI names them", () => {
    const line: GateCharacterLine = {
      character_id: 90000002,
      name: "Bee",
      corporation: { id: 98000001, name: "Night Owls" },
      alliance: { id: 99000001, name: null },
      gate: { kind: "NotAllowed" },
      left_out: true,
    };
    expect(affiliationText(line)).toBe("Night Owls · #99000001");
    expect(affiliationText({ ...line, corporation: null, alliance: null })).toBe("");
  });

  it("says who you are shown as", () => {
    expect(shownAsText(["Arr Glarks", "Scout"])).toBe(
      "You're shown as Arr Glarks, Scout",
    );
    expect(shownAsText([])).toBe(
      "You're shown as nobody yet: switch a character on in the Characters menu",
    );
  });
});

describe("waitingTroubleText", () => {
  const waiting = (refusal: MapEntry["refusal"]): MapEntry => ({
    map_id: "m1",
    name: "Night Ops",
    active: true,
    arrived: false,
    reachable_peers: 0,
    known_peers: 1,
    last_synced_at: null,
    refusal,
    gated: true,
    may_rename: false,
  });

  it("says a gated map with no character switched on can't sync, over any refusal", () => {
    const refused = waiting({ kind: "OurCharactersRefused", gate: "BadToken" });
    expect(waitingTroubleText(refused, ["m1"])).toBe(
      "Night Ops is gated and none of your characters is switched on for it, so it can't sync.",
    );
  });

  it("otherwise says why a peer won't sync, if one won't", () => {
    expect(waitingTroubleText(waiting({ kind: "NoGateToken" }), ["other"])).toBe(
      "None of your characters switched on for this map could get a gate token from EVE's login server; trying again.",
    );
    expect(waitingTroubleText(waiting(null), [])).toBeNull();
  });
});
