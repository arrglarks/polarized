import { describe, expect, test } from "vitest";
import type { ConnectionLine, DeadEnds, MapView, SystemCard } from "./bindings";
import { cardOf, countsText, folded, Unfolded } from "./folding";

const HOME = 31000709;
const A = 31000007;
const THERA = 31000005;
const D = 30002187;
const LS = 30000012;
const TURNUR = 30002086;
const LS2 = 30005000;

function card(id: number): SystemCard {
  return {
    id,
    name: `S${id}`,
    class: null,
    region: null,
    statics: [],
    effect: null,
    label: null,
    notes: null,
    home: id === HOME,
    pinned: false,
    hub: id === THERA || id === TURNUR,
    import_only: false,
    signatures: [],
    offered_for_removal: null,
  };
}

function link(a: number, b: number): ConnectionLine {
  const end = (system: number) => ({
    system,
    sig_id: null,
    hole_type: null,
    details: null,
    claimable: [],
    inferred_hole_type: null,
    possible_hole_types: null,
    class: null,
    no_type_fits: false,
    overridden_class: null,
    conflict: false,
  });
  return {
    id: `${a}:${b}`,
    a,
    b,
    collapsed: false,
    a_wormhole: end(a),
    b_wormhole: end(b),
    first_seen: 0,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    overridden_size: null,
    warning: false,
    eve_scout_entry: null,
  };
}

const thera: DeadEnds = { hub: THERA, systems: [LS, D], hs: 1, ls: 1, ns: 0, wh: 0 };
const turnur: DeadEnds = { hub: TURNUR, systems: [LS2], hs: 0, ls: 1, ns: 0, wh: 0 };

const view: MapView = {
  map_id: "00".repeat(16),
  name: "Home",
  homes: [HOME],
  may_edit_homes: true,
  systems: [HOME, A, THERA, D, LS, TURNUR, LS2].map(card),
  connections: [
    link(HOME, A),
    link(A, THERA),
    link(THERA, D),
    link(THERA, LS),
    link(A, TURNUR),
    link(TURNUR, LS2),
  ],
  unknowns: [
    { system: D, sig_id: "ABC-123" } as MapView["unknowns"][number],
    { system: A, sig_id: "DEF-456" } as MapView["unknowns"][number],
  ],
  has_hidden_chains: false,
  selected: null,
  picks: 0,
  followed: null,
  prompts: [],
  classes: [],
  sizes: [],
  dead_ends: [turnur, thera],
  kept_chains: [],
  eve_scout_import: { on: true, changed_at: null },
  remove_expired: { on: false, changed_at: null },
};

const ids = (v: MapView) => v.systems.map((s) => s.id);

describe("folded", () => {
  test("by default every hub's dead ends are folded away, lines and unknown systems too", () => {
    const f = folded(view, new Set());

    expect(ids(f.view)).toEqual([HOME, A, THERA, TURNUR]);
    expect(f.view.connections.map((c) => c.id)).toEqual([
      `${HOME}:${A}`,
      `${A}:${THERA}`,
      `${A}:${TURNUR}`,
    ]);
    expect(f.view.unknowns.map((u) => u.system)).toEqual([A]);
    expect(f.groups).toEqual([turnur, thera]);
    expect(f.unfolded).toEqual([]);
  });

  test("an unfolded hub shows its dead ends and offers to fold them again", () => {
    const f = folded(view, new Set([THERA]));

    expect(ids(f.view)).toEqual([HOME, A, THERA, D, LS, TURNUR]);
    expect(f.groups).toEqual([turnur]);
    expect(f.unfolded).toEqual([thera]);
  });

  test("an unfolded hub with no dead ends left offers nothing", () => {
    const f = folded({ ...view, dead_ends: [thera] }, new Set([TURNUR]));

    expect(f.unfolded).toEqual([]);
    expect(f.groups).toEqual([thera]);
  });

  test("a map without dead ends is left as it is", () => {
    const plain = { ...view, dead_ends: [] };
    expect(folded(plain, new Set()).view).toBe(plain);
  });
});

describe("cardOf", () => {
  test("a system has its own card", () => {
    expect(cardOf(folded(view, new Set()), A)).toBe(String(A));
  });

  test("a folded dead end is on its hub's folded card, until it is unfolded", () => {
    expect(cardOf(folded(view, new Set()), LS2)).toBe(`group:${TURNUR}`);
    expect(cardOf(folded(view, new Set([THERA])), LS)).toBe(String(LS));
    expect(cardOf(folded(view, new Set([THERA])), LS2)).toBe(`group:${TURNUR}`);
  });

  test("a system that isn't on the map has none", () => {
    expect(cardOf(folded(view, new Set()), 30000142)).toBeNull();
  });
});

describe("countsText", () => {
  test("names each class there is, in HS LS NS WH order", () => {
    expect(countsText({ hub: 1, systems: [], hs: 2, ls: 0, ns: 1, wh: 3 })).toBe(
      "2 HS · 1 NS · 3 WH",
    );
  });
});

describe("Unfolded", () => {
  test("unfolding is kept per map, and folding again forgets it", () => {
    const store = new Unfolded();
    const one = "01".repeat(16);
    const two = "02".repeat(16);

    store.unfold(one, THERA);
    expect([...store.of(one)]).toEqual([THERA]);
    expect([...store.of(two)]).toEqual([]);

    store.fold(one, THERA);
    expect([...store.of(one)]).toEqual([]);
  });

  test("a set handed out doesn't change behind its holder's back", () => {
    const store = new Unfolded();
    const map = "01".repeat(16);
    const before = store.of(map);

    store.unfold(map, THERA);
    expect([...before]).toEqual([]);
    expect(store.of(map)).not.toBe(before);
  });
});
