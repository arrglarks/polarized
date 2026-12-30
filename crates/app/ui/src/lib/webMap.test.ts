import { expect, test } from "vitest";
import type { ConnectionLine, MapView, UnknownSystem } from "./bindings";
import { labelWidthsOf, webMapOf } from "./webMap";

const H = 60 * 60 * 1000;
const connection = (id: string, a: number, b: number, more: Partial<ConnectionLine> = {}) =>
  ({
    id, a, b, collapsed: false, estimate: null, size: null, size_inferred: false, warning: false,
    reported: { eol: null, mass: null, collapsed: null },
    a_wormhole: { sig_id: "ABC-123", conflict: false }, b_wormhole: { sig_id: null, conflict: false },
    ...more,
  }) as ConnectionLine;
const unknown = (system: number, sig_id: string, expires_at: number, more: Partial<UnknownSystem> = {}) =>
  ({
    system, sig_id, expires_at, estimate: null, size: null, size_inferred: false, warning: false,
    reported: { eol: null, mass: null }, ...more,
  }) as UnknownSystem;

test("the web gets the whole map, dead ends unfolded, without what has expired", () => {
  const view = {
    homes: [2, 1],
    systems: [{ id: 1, name: "One" }, { id: 2, name: "Two" }, { id: 3, name: "Three" }],
    connections: [connection("1:2", 1, 2), connection("2:3", 2, 3)],
    unknowns: [unknown(1, "AAA-111", 5 * H), unknown(3, "BBB-222", 6 * H)],
    dead_ends: [{ hub: 2, systems: [3], hs: 0, ls: 0, ns: 0, wh: 1 }],
  } as unknown as MapView;
  expect(webMapOf(view, new Set([2]), 5 * H)).toEqual({
    homes: [2, 1],
    systems: [{ id: 1 }, { id: 2 }, { id: 3 }],
    connections: [
      { id: "1:2", a: 1, b: 2, a_wormhole: { sig_id: "ABC-123" }, b_wormhole: { sig_id: null } },
      { id: "2:3", a: 2, b: 3, a_wormhole: { sig_id: "ABC-123" }, b_wormhole: { sig_id: null } },
    ],
    unknowns: [{ system: 3, sig_id: "BBB-222" }],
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
  );
  // "⚠ XL · 3h", "⚠" and "L", each with 3 px on both sides.
  expect(widths).toEqual({ "1:2": 96, "1:4": 16, "unknown:1/AAA-111": 16 });
});
