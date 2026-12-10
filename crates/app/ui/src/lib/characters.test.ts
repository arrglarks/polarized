import { describe, expect, test } from "vitest";
import type { MapEntry } from "./bindings";
import {
  loginText,
  needsAttention,
  sharedCharacterQuestion,
  statusText,
  switchRows,
} from "./characters";

const now = 1_800_000_000_000;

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
  });
  const maps = [entry("a", "Corp", false), entry("b", "Home", true)];

  test("names each map's switch, in the switcher's order", () => {
    const switches = [
      { map_id: "b", on: false },
      { map_id: "a", on: true },
    ];
    expect(switchRows(switches, maps)).toEqual([
      { mapId: "a", name: "Corp", on: true },
      { mapId: "b", name: "Home", on: false },
    ]);
  });

  test("leaves out switches for maps not in the switcher yet", () => {
    expect(switchRows([{ map_id: "c", on: true }], maps)).toEqual([]);
  });
});

describe("sharedCharacterQuestion", () => {
  test("names the character and the maps it would be on in", () => {
    expect(sharedCharacterQuestion("Arr Glarks", ["Corp", "Home"])).toBe(
      "Switch Arr Glarks on in Corp and Home? Anyone in two of these maps " +
        "could tell they are yours. You're only asked this once.",
    );
    expect(sharedCharacterQuestion("Arr", ["A", "B", "C"])).toContain("in A, B and C?");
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
