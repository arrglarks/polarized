import { describe, expect, test } from "vitest";
import type { CharacterEntry, EsiReason, MapEntry, PresenceShown } from "./bindings";
import {
  GATE_LOGIN_WAITING,
  checkMark,
  checkingText,
  gateLoginExpiredText,
  gateLoginText,
  gatedWithoutCharacterText,
  loginText,
  menuNeedsAttention,
  needsAttention,
  logoutQuestion,
  othersSeeText,
  statusText,
  switchNote,
  switchQuestion,
  switchRows,
} from "./characters";

const now = 1_800_000_000_000;
const EVERYTHING: PresenceShown = { location: true, ship: "WithName" };
const HIDDEN: PresenceShown = { location: false, ship: "Hidden" };

describe("statusText", () => {
  test("says a working login is logged in", () => {
    expect(statusText({ kind: "Ok" }, now)).toBe("Logged in");
  });

  test("tells the user to log in again when the token expired", () => {
    expect(statusText({ kind: "TokenExpired" }, now)).toBe(
      "Login expired: log in again",
    );
  });

  test("says when an ESI error is retried", () => {
    expect(statusText({ kind: "EsiError", retry_at: now + 90_000 }, now)).toBe(
      "EVE servers unreachable, retrying in 2 min",
    );
    expect(statusText({ kind: "EsiError", retry_at: now + 20_000 }, now)).toBe(
      "EVE servers unreachable, retrying in 20 s",
    );
    expect(statusText({ kind: "EsiError", retry_at: now - 1 }, now)).toBe(
      "EVE servers unreachable, retrying",
    );
  });

  test("says offline", () => {
    expect(statusText({ kind: "Offline" }, now)).toBe("Offline");
  });
});

describe("needsAttention", () => {
  test("flags expired logins and ESI errors only", () => {
    expect(needsAttention({ kind: "Ok" })).toBe(false);
    expect(needsAttention({ kind: "Offline" })).toBe(false);
    expect(needsAttention({ kind: "TokenExpired" })).toBe(true);
    expect(needsAttention({ kind: "EsiError", retry_at: now })).toBe(true);
  });
});

describe("switchRows", () => {
  const entry = (map_id: string, name: string, active: boolean): MapEntry => ({
    map_id,
    name,
    active,
    arrived: true,
    reachable_peers: 0,
    known_peers: 0,
    last_synced_at: null,
    refusal: null,
    gated: false,
    may_rename: true,
  });
  const maps =[entry("a", "Corp", false), entry("b", "Home", true)];

  test("names each map's switch, in the switcher's order", () => {
    const switches = [
      { map_id: "b", on: false, gated: true, check: "NotAllowed" as const, presence_shown: HIDDEN },
      { map_id: "a", on: true, gated: false, check: null, presence_shown: EVERYTHING },
    ];
    expect(switchRows(switches, maps)).toEqual([
      { mapId: "a", name: "Corp", on: true, gated: false, check: null, shown: EVERYTHING },
      { mapId: "b", name: "Home", on: false, gated: true, check: "NotAllowed", shown: HIDDEN },
    ]);
  });

  test("leaves out switches for maps not in the switcher yet", () => {
    expect(
      switchRows(
        [{ map_id: "c", on: true, gated: false, check: null, presence_shown: EVERYTHING }],
        maps,
      ),
    ).toEqual([]);
  });
});

describe("switchQuestion", () => {
  test("asks before a character is shared by two maps, with a plain Switch on", () => {
    expect(
      switchQuestion({ kind: "NeedsConfirmation", character: "Arr Glarks", maps: ["Corp", "Home"] }),
    ).toEqual({
      kind: "share",
      message: "Switch Arr Glarks on in Corp and Home?",
      detail: "Anyone in two of these maps could tell they are yours. You're only asked this once.",
      verb: "Switch on",
      busyVerb: "Switching on…",
      danger: false,
    });
    expect(
      switchQuestion({ kind: "NeedsConfirmation", character: "Arr", maps: ["A", "B", "C"] })
        ?.message,
    ).toBe("Switch Arr on in A, B and C?");
  });

  test("asks for the gate login a passing character needs, with a plain Log in for gating", () => {
    expect(switchQuestion({ kind: "NeedsGateLogin", character: "Arr", map: "Night Ops" })).toEqual({
      kind: "gateLogin",
      message: "Log in Arr for gating on Night Ops?",
      detail:
        "Arr passes. Members of Night Ops check it themselves, so it needs a gate login: " +
        "a second EVE login that proves who it is and grants no access.",
      verb: "Log in for gating",
      danger: false,
    });
  });

  test("asks before the last character on a gated map is switched off, with a danger Switch off", () => {
    expect(
      switchQuestion({ kind: "NeedsLastOffConfirmation", character: "Arr", map: "Night Ops" }),
    ).toEqual({
      kind: "lastOff",
      message: "Switch Arr off Night Ops?",
      detail:
        "It's your last character on Night Ops. Switching it off disconnects you: " +
        "you keep your copy, but get no new updates.",
      verb: "Switch off",
      busyVerb: "Switching off…",
      danger: true,
    });
  });

  test("asks nothing when switched or refused", () => {
    expect(switchQuestion({ kind: "Switched" })).toBeNull();
    expect(switchQuestion({ kind: "NotAllowed", character: "Scout", map: "Night Ops" })).toBeNull();
    expect(switchQuestion({ kind: "Unverifiable", character: "Scout", map: "Night Ops" })).toBeNull();
  });
});

describe("logoutQuestion", () => {
  test("names the character and what logging out costs", () => {
    expect(logoutQuestion("Arr Glarks")).toEqual({
      message: "Log out Arr Glarks?",
      detail: "You'll need to log in through EVE again to use it.",
    });
  });
});

describe("loginText", () => {
  test("offers a login when none is running", () => {
    expect(loginText(null)).toEqual({ button: "Log in a character", hint: null });
  });

  test("points to the browser while SSO is open there", () => {
    expect(loginText("WaitingForBrowser")).toEqual({
      button: "Waiting for the browser…",
      hint: "Finish the login in your browser.",
    });
  });

  test("points to the keychain prompt once the browser is done", () => {
    expect(loginText("SavingToKeychain")).toEqual({
      button: "Saving to your keychain…",
      hint: "Check for a keychain prompt; it may be behind other windows.",
    });
  });
});

describe("gated switches", () => {
  test("marks a character's check against a gated map's policy", () => {
    expect(checkMark("Passes")).toBe("✓");
    expect(checkMark("NotAllowed")).toBe("✗");
    expect(checkMark("Unverifiable")).toBe("?");
    expect(checkMark(null)).toBe("");
  });

  test("says the character is being checked while switching on", () => {
    expect(checkingText("Arr Glarks")).toBe(
      "Checking Arr Glarks's corp and alliance…",
    );
  });

  test("words a refused switch-on as an inline red line", () => {
    expect(
      switchNote({ kind: "NotAllowed", character: "Scout", map: "Night Ops" }),
    ).toEqual({
      kind: "failure",
      text: "Scout isn't in an allowed corp or alliance of Night Ops.",
    });
    expect(
      switchNote({
        kind: "Unverifiable",
        character: "Scout",
        map: "Night Ops",
      }),
    ).toEqual({
      kind: "failure",
      text: "Can't check Scout: the EVE servers gave no answer for it. Try again later.",
    });
    expect(
      switchNote({ kind: "NotOnAcl", character: "Bee", map: "Night Ops", reason: "Rust's words." }),
    ).toEqual({
      kind: "failure",
      text: "Rust's words.",
    });
  });

  test("says where the gate login is waiting", () => {
    expect(GATE_LOGIN_WAITING).toBe("Finish the gate login in your browser…");
  });

  test("has no red line for a question", () => {
    expect(switchNote({ kind: "NeedsGateLogin", character: "Arr", map: "Night Ops" })).toBeNull();
    expect(
      switchNote({ kind: "NeedsLastOffConfirmation", character: "Arr", map: "Night Ops" }),
    ).toBeNull();
  });

  test("has nothing to say once switched", () => {
    expect(switchNote({ kind: "Switched" })).toBeNull();
    expect(
      switchNote({
        kind: "NeedsConfirmation",
        character: "Arr",
        maps: ["A", "B"],
      }),
    ).toBeNull();
  });

  test("shows a held gate login in the status line", () => {
    expect(gateLoginText(true)).toBe("gate login ✓");
    expect(gateLoginText(false)).toBeNull();
  });

  test("flags the menu when a gated map has no character on", () => {
    expect(menuNeedsAttention([character({})], [])).toBe(false);
    expect(menuNeedsAttention([character({})], ["m"])).toBe(true);
    expect(menuNeedsAttention([character({ status: { kind: "TokenExpired" } })], [])).toBe(true);
    expect(gatedWithoutCharacterText("Night Ops")).toBe(
      "Night Ops is gated and none of your characters is switched on for it, so it can't sync.",
    );
  });
});

/** N4 of #541. */
test("jumps from EVE's servers are nothing to look at, whatever the reason", () => {
  const reasons: EsiReason[] = ["NoLog", "MissedJump", "Mismatch", "Unreadable", "NotUnderstood"];
  for (const reason of reasons) {
    const arr = character({ jump_source: { kind: "Esi", reason } });
    expect(menuNeedsAttention([arr], [])).toBe(false);
  }
});

describe("a character on for a gated map without a gate login", () => {
  const gated = {
    map_id: "g",
    on: true,
    gated: true,
    check: "Passes" as const,
    presence_shown: EVERYTHING,
  };
  const ungated = { map_id: "u", on: true, gated: false, check: null, presence_shown: EVERYTHING };

  test("flags the menu and its row", () => {
    const arr = character({ gate_login: false, switches: [ungated, gated] });
    expect(menuNeedsAttention([arr], [])).toBe(true);
    expect(gateLoginExpiredText(arr)).toBe("Gate login expired: log in again");
  });

  test("is fine when only on for ungated maps", () => {
    const arr = character({
      gate_login: false,
      switches: [ungated, { ...gated, on: false }],
    });
    expect(menuNeedsAttention([arr], [])).toBe(false);
    expect(gateLoginExpiredText(arr)).toBeNull();
  });

  test("is fine once it holds a gate login", () => {
    const arr = character({ gate_login: true, switches: [gated] });
    expect(menuNeedsAttention([arr], [])).toBe(false);
    expect(gateLoginExpiredText(arr)).toBeNull();
  });
});

function character(fields: Partial<CharacterEntry>): CharacterEntry {
  return {
    character_id: 1,
    name: "Arr",
    status: { kind: "Ok" },
    switches: [],
    gate_login: false,
    jump_source: null,
    ...fields,
  };
}

describe("othersSeeText", () => {
  test("lists what the map's other members see", () => {
    expect(othersSeeText(EVERYTHING)).toBe("Others see its location, ship and ship name");
    expect(othersSeeText({ location: true, ship: "WithoutName" })).toBe(
      "Others see its location and ship",
    );
    expect(othersSeeText({ location: false, ship: "WithName" })).toBe(
      "Others see its ship and ship name",
    );
    expect(othersSeeText({ location: true, ship: "Hidden" })).toBe("Others see its location");
  });

  test("says when only whether it is online is left", () => {
    expect(othersSeeText(HIDDEN)).toBe("Others see only whether it is online");
  });
});
