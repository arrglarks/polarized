import { describe, expect, test } from "vitest";
import type { MapView, PresenceEntry, SystemCard } from "./bindings";
import { flowGraph, withPilots } from "./flow";

const HOME = 31000709;
const NEXT = 31000007;
const JITA = 30000142;

function card(id: number, extra: Partial<SystemCard> = {}): SystemCard {
  return {
    id,
    name: `S${id}`,
    class: null,
    region: null,
    statics: [],
    effect: null,
    label: null,
    notes: null,
    home: false,
    pinned: false,
    signatures: [],
    offered_for_removal: [],
    ...extra,
  };
}

const view: MapView = {
  map_id: "00".repeat(16),
  name: "Home",
  homes: [HOME],
  systems: [card(JITA), card(NEXT), card(HOME, { home: true })],
  connections: [
    { id: `${JITA}:${NEXT}`, a: JITA, b: NEXT, collapsed: true },
    { id: `${NEXT}:${HOME}`, a: NEXT, b: HOME, collapsed: false },
  ],
  selected: null,
};

describe("flowGraph", () => {
  test("every system is a card nobody can drag or connect by hand", () => {
    const { nodes } = flowGraph(view, null);

    expect(nodes.map((n) => n.id).sort()).toEqual(
      [JITA, NEXT, HOME].map(String).sort(),
    );
    for (const n of nodes) {
      expect(n.draggable).toBe(false);
      expect(n.connectable).toBe(false);
      expect(n.type).toBe("system");
    }
  });

  test("cards sit where the layout puts them, left to right from home", () => {
    const { nodes } = flowGraph(view, null);
    const x = (id: number) => nodes.find((n) => n.id === String(id))!.position.x;

    expect(x(HOME)).toBeLessThan(x(NEXT));
    expect(x(NEXT)).toBeLessThan(x(JITA));
  });

  test("connections run away from home and show whether they are collapsed", () => {
    const { edges } = flowGraph(view, null);

    expect(
      edges.map((e) => [e.source, e.target, e.data?.collapsed]),
    ).toEqual([
      [String(NEXT), String(JITA), true],
      [String(HOME), String(NEXT), false],
    ]);
    expect(edges[0].class).toContain("collapsed");
    expect(edges[1].class ?? "").not.toContain("collapsed");
  });

  test("the selected system stays selected across updates", () => {
    const { nodes } = flowGraph(view, NEXT);

    expect(nodes.filter((n) => n.selected).map((n) => n.id)).toEqual([
      String(NEXT),
    ]);
  });
});

describe("withPilots", () => {
  test("puts each system's characters on its card without moving it", () => {
    const arr: PresenceEntry = {
      character_id: 1,
      name: "Arr Glarks",
      ours: true,
      online: true,
      system_id: HOME,
      system_name: "J123555",
      ship_type_name: "Heron",
      ship_name: "Scout",
      last_heard_at: 5,
    };
    const { nodes } = flowGraph(view, null);
    const piloted = withPilots(nodes, new Map([[HOME, [arr]]]), 7);
    const home = piloted.find((n) => n.id === String(HOME))!;
    expect(home.data.pilots).toEqual([arr]);
    expect(home.data.now).toBe(7);
    expect(home.position).toEqual(nodes.find((n) => n.id === String(HOME))!.position);
    expect(piloted.find((n) => n.id === String(JITA))!.data.pilots).toEqual([]);
  });
});
