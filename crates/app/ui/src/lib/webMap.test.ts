import { describe, expect, test } from "vitest";
import type { ConnectionLine, MapView, SystemCard, UnknownSystem } from "./bindings";
import { ALL_PARTS } from "./lineParts";
import { labelWidthsOf, signaturesIntoOf, stillShown, webMapOf, writtenOn } from "./webMap";

const H = 60 * 60 * 1000;
const connection = (id: string, a: number, b: number, more: Partial<ConnectionLine> = {}) =>
  ({
    id, a, b, first_seen: H, collapsed: false, estimate: null, size: null, size_inferred: false, warning: false,
    reported: { eol: null, mass: null, collapsed: null },
    a_wormhole: { sig_id: "ABC-123", conflict: false }, b_wormhole: { sig_id: null, conflict: false },
    ...more,
  }) as ConnectionLine;
const unknown = (system: number, sig_id: string, expires_at: number, more: Partial<UnknownSystem> = {}) =>
  ({
    system, sig_id, expires_at, estimate: null, size: null, size_inferred: false, warning: false,
    reported: { eol: null, mass: null }, ...more,
  }) as UnknownSystem;

test("the web gets the whole map, dead ends unfolded, and nothing it doesn't use", () => {
  const view = {
    homes: [2, 1],
    systems: [{ id: 1, name: "One" }, { id: 2, name: "Two" }, { id: 3, name: "Three" }],
    connections: [connection("1:2", 1, 2), connection("2:3", 2, 3)],
    unknowns: [unknown(1, "AAA-111", 5 * H), unknown(3, "BBB-222", 6 * H)],
    dead_ends: [{ hub: 2, systems: [3], hs: 0, ls: 0, ns: 0, wh: 1 }],
  } as unknown as MapView;
  expect(webMapOf({ view, unfolded: new Set([2]) })).toEqual({
    homes: [2, 1],
    systems: [{ id: 1 }, { id: 2 }, { id: 3 }],
    connections: [
      { id: "1:2", a: 1, b: 2, first_seen: H, a_wormhole: { sig_id: "ABC-123" }, b_wormhole: { sig_id: null } },
      { id: "2:3", a: 2, b: 3, first_seen: H, a_wormhole: { sig_id: "ABC-123" }, b_wormhole: { sig_id: null } },
    ],
    unknowns: [{ system: 1, sig_id: "AAA-111" }, { system: 3, sig_id: "BBB-222" }],
    dead_ends: [{ hub: 2, systems: [3] }],
    unfolded: [2],
  });
});

test("each label's width is that of its short text and the room beside it, by its line's ID", () => {
  const estimate = { eol4h_at: 0, eol1h_at: 3 * H, expires_at: 4 * H };
  const widths = labelWidthsOf(
    {
      connections: [
        connection("1:2", 1, 2, { size: "XL", warning: true, estimate }),
        connection("1:3", 1, 3),
        connection("1:4", 1, 4, { a_wormhole: { sig_id: "ABC-123", conflict: true } as ConnectionLine["a_wormhole"] }),
      ],
      unknowns: [unknown(1, "AAA-111", 9 * H, { size: "L" }), unknown(1, "BBB-222", 9 * H)],
    },
    H / 2,
    (text) => 10 * text.length,
    ALL_PARTS,
  );
  // "⚠ XL · 3h", "⚠" and "L", each with 3 px on both sides.
  expect(widths).toEqual({ "1:2": 96, "1:4": 16, "unknown:1/AAA-111": 16 });
});

test("both signatures of a connection are at the card they lead into, with the room they take (#806)", () => {
  const system = (id: number, name: string, ...ids: string[]) => ({ id, name, signatures: ids.map((sig_id) => ({ sig_id })) });
  const sigs = (a: string | null, b: string | null) =>
    ({ a_wormhole: { sig_id: a }, b_wormhole: { sig_id: b } }) as Partial<ConnectionLine>;
  const drawn = {
    systems: [
      system(1, "J114337", "QKD-418", "RMV-277", "RMV-951"),
      system(2, "J160941", "ZTA-905"),
      system(3, "J152301"),
    ] as unknown as SystemCard[],
    connections: [
      connection("1:2", 1, 2, sigs("QKD-418", "ZTA-905")),
      connection("1:3", 1, 3, sigs("RMV-277", null)),
      connection("2:3", 2, 3, sigs(null, null)),
    ],
  };
  expect(signaturesIntoOf(drawn)).toEqual({
    "1:2": {
      2: { text: "QKD", title: "QKD-418 in J114337 leads here", width: 25 },
      1: { text: "ZTA", title: "ZTA-905 in J160941 leads here", width: 25 },
    },
    "1:3": { 3: { text: "RMV-277", title: "RMV-277 in J114337 leads here", width: 50 } },
    "2:3": {},
  });
});

test("what is switched off takes no room on the lines, and the web is told that others show (#586)", () => {
  const estimate = { eol4h_at: 0, eol1h_at: 3 * H, expires_at: 4 * H };
  const mass = { mass: "Reduced" as const, at: 0 };
  const drawn = {
    systems: [{ id: 1, name: "One", signatures: [{ sig_id: "ABC-123" }] }, { id: 2, name: "Two", signatures: [] }] as unknown as SystemCard[],
    connections: [
      connection("1:2", 1, 2, { size: "XL", estimate, reported: { eol: null, mass, collapsed: null } }),
      connection("1:3", 1, 2, { size: "L" }),
    ],
    unknowns: [unknown(1, "AAA-111", 9 * H, { size: "L", reported: { eol: null, mass } })],
  };
  const written = (off: Partial<typeof ALL_PARTS>) =>
    writtenOn(drawn, { now: H / 2, parts: { ...ALL_PARTS, ...off }, widthOf: (text) => 10 * text.length });
  const every = written({});
  // "XL · 3h · <50%", "L" and "L · <50%", each with 3 px on both sides.
  expect(every.labelWidths).toEqual({ "1:2": 146, "1:3": 16, "unknown:1/AAA-111": 86 });
  expect(every.signatures["1:2"][2].text).toBe("ABC");

  // "3h · <50%" and "<50%".
  const noSize = written({ size: false });
  expect(noSize.labelWidths).toEqual({ "1:2": 96, "unknown:1/AAA-111": 46 });
  expect(noSize.signatures).toEqual(every.signatures);
  const noSignature = written({ signature: false });
  expect(noSignature.labelWidths).toEqual(every.labelWidths);
  expect(Object.values(noSignature.signatures).flatMap(Object.values)).toEqual([]);

  expect(written({}).partsKey).toBe(every.partsKey);
  const keys = [{}, { signature: false }, { size: false }, { timeLeft: false }, { mass: false }].map((off) => written(off).partsKey);
  expect(new Set(keys).size).toBe(5);
});

describe("while a new picture is worked out (#688 D28)", () => {
  const system = (id: number, name: string) => ({ id, name });
  const group = (hub: number, ...systems: number[]) => ({ hub, systems, hs: 0, ls: 0, ns: 0, wh: systems.length });
  const was = {
    view: {
      homes: [1],
      systems: [system(1, "One"), system(2, "Two"), system(3, "Three")],
      connections: [connection("1:2", 1, 2), connection("2:3", 2, 3)],
      unknowns: [unknown(1, "AAA-111", 9 * H), unknown(2, "BBB-222", 9 * H)],
      dead_ends: [group(2, 3)],
      kept_chains: [],
      prompts: [],
    } as unknown as MapView,
    unfolded: new Set<number>(),
  };
  const now = {
    view: {
      homes: [1, 4],
      systems: [system(4, "Four"), system(2, "Renamed"), system(1, "One")],
      connections: [connection("2:4", 2, 4), connection("1:2", 1, 2, { collapsed: true })],
      unknowns: [unknown(1, "AAA-111", 9 * H, { size: "L" }), unknown(4, "CCC-333", 9 * H)],
      dead_ends: [group(4, 5)],
      kept_chains: [],
      prompts: [{ system_id: 2 }],
    } as unknown as MapView,
    unfolded: new Set([2]),
  };

  test("what has come and gone since the old one waits, but what is on it says what it does now", () => {
    const { view, unfolded } = stillShown(was, now);
    expect(view.systems).toEqual([system(1, "One"), system(2, "Renamed"), system(3, "Three")]);
    expect(view.connections).toEqual([connection("1:2", 1, 2, { collapsed: true }), connection("2:3", 2, 3)]);
    expect(view.unknowns).toEqual([unknown(1, "AAA-111", 9 * H, { size: "L" }), unknown(2, "BBB-222", 9 * H)]);
    expect(view.prompts).toEqual([{ system_id: 2 }]);
  });

  test("hubs stay folded or unfolded as they were, with the dead ends they had", () => {
    const { view, unfolded } = stillShown(was, now);
    expect(unfolded).toBe(was.unfolded);
    expect(view.dead_ends).toEqual([group(2, 3)]);
    // With the same ones, it says what it does now.
    const counted = { ...group(2, 3), hs: 1, wh: 0 };
    const same = { ...now, view: { ...now.view, dead_ends: [counted] } };
    expect(stillShown(was, same).view.dead_ends).toEqual([counted]);
  });

  test("a chain that nothing anchors stays dimmed until it goes", () => {
    const by = { kind: "Wait", hides_at: H } as const;
    const kept = (map: typeof was, ...chains: number[][]) => ({
      ...map,
      view: { ...map.view, kept_chains: chains.map((systems) => ({ systems, by })) },
    });
    const shown = (before: number[][], after: number[][]) =>
      stillShown(kept(was, ...before), kept(now, ...after)).view.kept_chains.map((c) => c.systems);
    // 3 is the only one that isn't on the map any more.
    expect(shown([[3]], [])).toEqual([[3]]);
    expect(shown([[2, 3]], [[2, 4]]), "its other half goes on").toEqual([[2, 4], [3]]);
    expect(shown([[1, 2]], []), "it has an anchor again").toEqual([]);
  });

  test("before the first picture nothing shows", () => {
    const { view, unfolded } = stillShown(null, now);
    expect(view).toMatchObject({ systems: [], connections: [], unknowns: [], dead_ends: [] });
    expect(unfolded.size).toBe(0);
  });
});
