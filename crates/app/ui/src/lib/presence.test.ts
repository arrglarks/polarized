import { describe, expect, test } from "vitest";
import type { PresenceEntry } from "./bindings";
import { isStale, placePresence, shipText, staleAge, staleText } from "./presence";

const now = 1_800_000_000_000;

function entry(over: Partial<PresenceEntry>): PresenceEntry {
  return {
    character_id: 1,
    name: "Arr Glarks",
    ours: true,
    online: true,
    system_id: 31000709,
    system_name: "J123555",
    ship_type_name: "Heron",
    ship_name: "Scout",
    last_heard_at: now,
    stale: false,
    ...over,
  };
}

describe("placePresence", () => {
  test("puts an online character in a shown system on that system's card", () => {
    const arr = entry({});
    const placed = placePresence([arr], [31000709, 31000007]);
    expect(placed.onCards.get(31000709)).toEqual([arr]);
    expect(placed.list).toEqual([]);
  });

  test("lists a character in a system the map doesn't show", () => {
    const arr = entry({ system_id: 30000142 });
    const placed = placePresence([arr], [31000709]);
    expect(placed.onCards.size).toBe(0);
    expect(placed.list).toEqual([arr]);
  });

  test("lists offline characters and characters whose system isn't known", () => {
    const offline = entry({ character_id: 1, online: false });
    const nowhere = entry({ character_id: 2, system_id: null, system_name: null });
    const placed = placePresence([offline, nowhere], [31000709]);
    expect(placed.onCards.size).toBe(0);
    expect(placed.list).toEqual([offline, nowhere]);
  });

  test("keeps several characters on one card in topic order", () => {
    const a = entry({ character_id: 1, name: "A" });
    const b = entry({ character_id: 2, name: "B" });
    expect(placePresence([a, b], [31000709]).onCards.get(31000709)).toEqual([a, b]);
  });
});

describe("isStale", () => {
  test("our own character is stale only when Rust says polling it fails", () => {
    expect(isStale(entry({ last_heard_at: now - 3_600_000 }))).toBe(false);
    expect(isStale(entry({ stale: true }))).toBe(true);
  });

  test("a peer's character is stale only when Rust says so, however old", () => {
    // Rust marks it stale 150 s after its last snapshot or as soon as its
    // connection drops (ADR 0008).
    expect(isStale(entry({ ours: false, last_heard_at: now - 3_600_000 }))).toBe(false);
    expect(isStale(entry({ ours: false, last_heard_at: now, stale: true }))).toBe(true);
  });
});

describe("staleText", () => {
  test("says our own character may be out of date", () => {
    expect(staleText(entry({ stale: true }), now)).toBe("may be out of date");
  });

  test("says how long ago a peer's character was last heard from", () => {
    const peer = (last_heard_at: number) => entry({ ours: false, last_heard_at });
    expect(staleText(peer(now - 20_000), now)).toBe("last heard just now");
    expect(staleText(peer(now - 150_000), now)).toBe("last heard 3 min ago");
    expect(staleText(peer(now - 3 * 3_600_000), now)).toBe("last heard 3 h ago");
  });
});

describe("staleAge", () => {
  test("says briefly how long ago a peer's character was last heard from", () => {
    const peer = (last_heard_at: number) => entry({ ours: false, last_heard_at });
    expect(staleAge(peer(now - 20_000), now)).toBe("just now");
    expect(staleAge(peer(now - 150_000), now)).toBe("3 min ago");
  });
});

describe("shipText", () => {
  test("names the ship type and the ship", () => {
    expect(shipText(entry({}))).toBe("Heron “Scout”");
  });

  test("shows what is known", () => {
    expect(shipText(entry({ ship_name: null }))).toBe("Heron");
    expect(shipText(entry({ ship_type_name: null }))).toBe("“Scout”");
    expect(shipText(entry({ ship_type_name: null, ship_name: null }))).toBe("");
  });
});
