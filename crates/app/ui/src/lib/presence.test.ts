import { describe, expect, test } from "vitest";
import type { OfflineCharacter, Presence, PresenceEntry } from "./bindings";
import { offlineText, placePresence, shipText, staleText, whereText } from "./presence";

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
    location_hidden: false,
    ship_hidden: false,
    last_heard_at: now,
    stale: false,
    ...over,
  };
}

function offline(over: Partial<OfflineCharacter>): OfflineCharacter {
  return { character_id: 9, name: "Off Line", joined_at: now, last_seen_at: null, ...over };
}

function topic(characters: PresenceEntry[], offline: OfflineCharacter[] = []): Presence {
  return { map_id: "00", characters, offline };
}

describe("placePresence", () => {
  test("puts an online character in a shown system on that system's card", () => {
    const arr = entry({});
    const placed = placePresence(topic([arr]), [31000709, 31000007]);
    expect(placed.onCards.get(31000709)).toEqual([arr]);
  });

  test("lists every online character, on a card or not", () => {
    const onCard = entry({ character_id: 1 });
    const elsewhere = entry({ character_id: 2, system_id: 30000142 });
    const nowhere = entry({ character_id: 3, system_id: null, system_name: null });
    const placed = placePresence(topic([onCard, elsewhere, nowhere]), [31000709]);
    expect([...placed.onCards.keys()]).toEqual([31000709]);
    expect(placed.online).toEqual([onCard, elsewhere, nowhere]);
  });

  test("a stale character counts under what it last reported", () => {
    const on = entry({ character_id: 1, stale: true });
    const off = entry({ character_id: 2, stale: true, online: false });
    const placed = placePresence(topic([on, off], [offline({ character_id: 2 })]), [31000709]);
    expect(placed.online).toEqual([on]);
    expect(placed.offline.map((c) => [c.character_id, c.reported])).toEqual([[2, off]]);
  });

  test("lists an offline character nobody reports", () => {
    const gone = offline({});
    const placed = placePresence(topic([], [gone]), [31000709]);
    expect(placed.online).toEqual([]);
    expect(placed.offline).toEqual([{ ...gone, reported: null }]);
  });

  test("keeps several characters on one card in topic order", () => {
    const a = entry({ character_id: 1, name: "A" });
    const b = entry({ character_id: 2, name: "B" });
    expect(placePresence(topic([a, b]), [31000709]).onCards.get(31000709)).toEqual([a, b]);
  });

  test("shows nobody before the topic has arrived", () => {
    const placed = placePresence(null, [31000709]);
    expect([placed.onCards.size, placed.online, placed.offline]).toEqual([0, [], []]);
  });
});

describe("offlineText", () => {
  const joined = new Date(now).toLocaleDateString();

  test("says when the character joined, and when it was last seen if it was", () => {
    expect(offlineText(offline({}), now)).toBe(`joined ${joined}`);
    expect(offlineText(offline({ last_seen_at: now - 180_000 }), now)).toBe(
      `joined ${joined}, last seen 3 min ago`,
    );
  });

  test("leaves out the date of a character that isn't on the roster", () => {
    expect(offlineText(offline({ joined_at: null }), now)).toBe("");
    expect(offlineText(offline({ joined_at: null, last_seen_at: now }), now)).toBe(
      "last seen just now",
    );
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

describe("shipText", () => {
  test("names the ship type and the ship", () => {
    expect(shipText(entry({}))).toBe("Heron “Scout”");
  });

  test("shows what is known", () => {
    expect(shipText(entry({ ship_name: null }))).toBe("Heron");
    expect(shipText(entry({ ship_type_name: null }))).toBe("“Scout”");
    expect(shipText(entry({ ship_type_name: null, ship_name: null }))).toBe("");
  });

  test("says a ship its member hides is hidden, not unknown", () => {
    const hidden = entry({ ours: false, ship_hidden: true, ship_type_name: null, ship_name: null });
    expect(shipText(hidden)).toBe("ship hidden");
  });
});

describe("whereText", () => {
  test("names the system", () => {
    expect(whereText(entry({}))).toBe("J123555");
  });

  test("is empty while the system isn't known yet", () => {
    expect(whereText(entry({ system_id: null, system_name: null }))).toBe("");
  });

  test("says a location its member hides is hidden, not unknown", () => {
    const hidden = entry({
      ours: false,
      location_hidden: true,
      system_id: null,
      system_name: null,
    });
    expect(whereText(hidden)).toBe("location hidden");
  });
});
