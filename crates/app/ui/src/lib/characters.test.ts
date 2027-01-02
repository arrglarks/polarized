import { describe, expect, test } from "vitest";
import type { CharacterEntry, CharacterStatus, EsiReason, MapEntry, PresenceShown } from "./bindings";
import {
  characterGroups,
  charactersHealth,
  checkMark,
  checkingText,
  gatingLoginText,
  loginText,
  mapsWithoutCharacter,
  mapWithoutCharacterText,
  pickedAfter,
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
const SECOND = 1_000;
const MINUTE = 60 * SECOND;

/** EVE's servers, gone for `ms`. */
const down = (ms: number): CharacterStatus => ({
  kind: "EsiError",
  since: now - ms,
  retry_at: now + 20 * SECOND,
});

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
    const since = now - MINUTE;
    expect(statusText({ kind: "EsiError", since, retry_at: now + 90_000 }, now)).toBe(
      "EVE servers didn't answer, trying again in 2 min",
    );
    expect(statusText({ kind: "EsiError", since, retry_at: now + 20_000 }, now)).toBe(
      "EVE servers didn't answer, trying again in 20 s",
    );
    expect(statusText({ kind: "EsiError", since, retry_at: now - 1 }, now)).toBe(
      "EVE servers didn't answer, trying again",
    );
  });

  test("says how long they have been gone once that is long", () => {
    expect(statusText(down(12 * MINUTE + 50 * SECOND), now)).toBe(
      "EVE servers not reached for 12 min, trying again in 20 s",
    );
  });

  test("says offline", () => {
    expect(statusText({ kind: "Offline" }, now)).toBe("Offline");
  });
});

function entry(map_id: string, name: string, active: boolean, gated = false): MapEntry {
  return {
    map_id,
    name,
    active,
    arrived: true,
    reachable_peers: 0,
    known_peers: 0,
    last_synced_at: null,
    refusal: null,
    gated,
    may_rename: true,
  };
}

describe("switchRows", () => {
  const maps = [entry("a", "Corp", false), entry("b", "Home", true)];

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

  test("asks to log a passing character in again if its login can't prove it", () => {
    expect(switchQuestion({ kind: "NeedsLogin", character: "Arr", map: "Night Ops" })).toEqual({
      kind: "login",
      message: "Log in Arr again?",
      detail:
        "Arr passes. Members of Night Ops check it themselves, but its EVE login is too old " +
        "or has expired, so it can't prove who it is. Logging in again fixes that.",
      verb: "Log in again",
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

  test("has no red line for a question", () => {
    expect(switchNote({ kind: "NeedsLogin", character: "Arr", map: "Night Ops" })).toBeNull();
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

});

/** A character's switch for map `map_id`. */
const on = (map_id: string, on = true) => ({
  map_id,
  on,
  gated: false,
  check: null,
  presence_shown: EVERYTHING,
});

describe("charactersHealth", () => {
  const HOME = entry("home", "Home", true);
  const OLD = entry("old", "Old chain", false);
  const arr = (fields: Partial<CharacterEntry> = {}) => character({ switches: [on("home")], ...fields });
  const bee = (fields: Partial<CharacterEntry> = {}) =>
    character({ character_id: 2, name: "Bee", switches: [], ...fields });
  const health = (list: CharacterEntry[], maps = [HOME], gatedWithout: string[] = []) =>
    charactersHealth(list, maps, gatedWithout, now);

  test("is green while all is well, also with a character offline", () => {
    const fine = { level: "ok", text: "everything is fine" };
    expect(health([arr()])).toEqual(fine);
    expect(health([arr({ status: { kind: "Offline" } }), bee()])).toEqual(fine);
  });

  test("turns from orange to red once EVE's servers have been gone for 5 minutes", () => {
    expect(health([arr({ status: down(5 * MINUTE - 1) })])).toEqual({
      level: "trouble",
      text: "EVE servers didn't answer, trying again",
    });
    expect(health([arr({ status: down(5 * MINUTE) })])).toEqual({
      level: "failed",
      text: "EVE servers not reached for 5 min",
    });
  });

  test("says an outage once, by the character it has hit longest", () => {
    const list = [arr({ status: down(2 * MINUTE) }), bee({ status: down(12 * MINUTE) })];
    expect(health(list)).toEqual({ level: "failed", text: "EVE servers not reached for 12 min" });
  });

  test("is red for an expired login, named once", () => {
    const expired = arr({ status: { kind: "TokenExpired" }, needs_login_for_gating: true });
    expect(health([expired, bee()])).toEqual({ level: "failed", text: "Arr: login expired" });
  });

  test("is orange for a login that can't sync gated maps", () => {
    expect(health([arr({ needs_login_for_gating: true })])).toEqual({
      level: "trouble",
      text: "Arr: log in again to sync gated maps",
    });
  });

  test("is orange while the active map or any gated map has no character on", () => {
    const night = entry("night", "Night Ops", false, true);
    expect(health([character({ switches: [on("home", false)] })])).toEqual({
      level: "trouble",
      text: "no character on for Home",
    });
    expect(health([arr()], [HOME, night], ["night"])).toEqual({
      level: "trouble",
      text: "no character on for Night Ops",
    });
  });

  test("leaves out an old map that is neither gated nor active", () => {
    expect(health([arr()], [OLD, HOME]).level).toBe("ok");
  });

  test("is orange with maps but nobody logged in, and green with neither", () => {
    expect(health([], [HOME], ["home"])).toEqual({ level: "trouble", text: "nobody is logged in" });
    expect(health([], [])).toEqual({ level: "ok", text: "nobody is logged in" });
  });

  test("says everything that is wrong, worst first", () => {
    const list = [
      arr({ needs_login_for_gating: true, switches: [] }),
      bee({ status: { kind: "TokenExpired" } }),
      character({ character_id: 3, name: "Cee", status: down(6 * MINUTE) }),
    ];
    expect(health(list)).toEqual({
      level: "failed",
      text:
        "EVE servers not reached for 6 min, Bee: login expired, " +
        "Arr: log in again to sync gated maps, no character on for Home",
    });
  });
});

describe("the warnings above the characters", () => {
  const home = entry("home", "Home", true);
  const night = entry("night", "Night Ops", false, true);

  test("say what a map misses with no character on", () => {
    expect(mapWithoutCharacterText(night)).toBe(
      "Night Ops is gated and none of your characters is switched on for it, so it can't sync.",
    );
    expect(mapWithoutCharacterText(home)).toBe(
      "None of your characters is switched on for Home, so their jumps aren't mapped there.",
    );
  });

  test("leave out the active map while there is nobody to switch on", () => {
    expect(mapsWithoutCharacter([character({})], [home, night], ["night"])).toEqual([home, night]);
    expect(mapsWithoutCharacter([], [home, night], ["night"])).toEqual([night]);
  });

  test("name an active map that is gated once", () => {
    const active = entry("night", "Night Ops", true, true);
    expect(mapsWithoutCharacter([character({})], [active], ["night"])).toEqual([active]);
  });
});

describe("characterGroups", () => {
  const value = (fields: Partial<CharacterEntry>) => characterGroups([character(fields)], now)[0].value;

  test("lists each character by its state and number of maps", () => {
    expect(characterGroups([character({ switches: [on("a"), on("b"), on("c", false)] })], now)).toEqual([
      { id: "1", title: "Arr", value: { text: "Logged in, 2 maps", trouble: false } },
    ]);
    expect(value({ switches: [on("a")] })?.text).toBe("Logged in, 1 map");
    expect(value({ status: { kind: "Offline" } })?.text).toBe("Offline, no maps");
  });

  test("lists what is wrong instead, in red or orange", () => {
    expect(value({ status: { kind: "TokenExpired" }, switches: [on("a")] })).toEqual({
      text: "Login expired",
      trouble: true,
    });
    expect(value({ status: down(7 * MINUTE) })).toEqual({
      text: "EVE servers not reached for 7 min",
      trouble: true,
    });
    expect(value({ status: down(MINUTE) })).toEqual({
      text: "EVE servers didn't answer, trying again",
      trouble: true,
      mild: true,
    });
    expect(value({ needs_login_for_gating: true })).toEqual({
      text: "Log in again",
      trouble: true,
      mild: true,
    });
  });

  test("lists a question that waits until its character shows", () => {
    const value = (fields: Partial<CharacterEntry>, asking: string[]) =>
      characterGroups([character(fields)], now, asking)[0].value;
    const asks = { text: "Needs an answer", trouble: true, mild: true };
    expect(value({}, ["1"])).toEqual(asks);
    expect(value({ needs_login_for_gating: true }, ["1"])).toEqual(asks);
    expect(value({ status: { kind: "TokenExpired" } }, ["1"])?.text).toBe("Login expired");
    expect(value({}, ["2"])?.text).toBe("Logged in, no maps");
  });
});

describe("pickedAfter", () => {
  const ids = (...ids: number[]) => ids.map((character_id) => character({ character_id }));

  test("keeps the picked character while it is there", () => {
    expect(pickedAfter(ids(1, 2, 3), ids(0, 1, 2), "2")).toBe("2");
  });

  test("picks the next one once it has logged out, or else the previous one", () => {
    expect(pickedAfter(ids(1, 2, 3), ids(1, 3), "2")).toBe("3");
    expect(pickedAfter(ids(1, 2, 3), ids(1, 2), "3")).toBe("2");
  });

  test("has the first one picked at first, and none without characters", () => {
    expect(pickedAfter([], ids(1, 2), "")).toBe("1");
    expect(pickedAfter(ids(1), [], "1")).toBe("");
  });
});

/** N4 of #541. */
test("jumps from EVE's servers are nothing to look at, whatever the reason", () => {
  const reasons: EsiReason[] = ["NoLog", "MissedJump", "Mismatch", "Unreadable", "NotUnderstood"];
  for (const reason of reasons) {
    const arr = character({ jump_source: { kind: "Esi", reason } });
    expect(charactersHealth([arr], [], [], now).level).toBe("ok");
  }
});

describe("a character on for a gated map whose login can't prove it", () => {
  test("is told to log in again", () => {
    const arr = character({ needs_login_for_gating: true });
    expect(gatingLoginText(arr)).toBe("Log in again to sync gated maps");
  });

  test("is fine once it has logged in again", () => {
    const arr = character({ needs_login_for_gating: false });
    expect(gatingLoginText(arr)).toBeNull();
  });
});

function character(fields: Partial<CharacterEntry>): CharacterEntry {
  return {
    character_id: 1,
    name: "Arr",
    status: { kind: "Ok" },
    switches: [],
    needs_login_for_gating: false,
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
