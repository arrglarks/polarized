import { describe, expect, test } from "vitest";
import type { ConnectionLine, MapView, PresenceEntry, SystemCard } from "./bindings";
import { flowGraph, withCharacters, withOutline, withRemoval } from "./flow";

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

function link(a: number, b: number, collapsed: boolean): ConnectionLine {
  const end = (system: number) => ({
    system,
    sig_id: null,
    hole_type: null,
    details: null,
  });
  return {
    id: `${a}:${b}`,
    a,
    b,
    collapsed,
    a_wormhole: end(a),
    b_wormhole: end(b),
    first_seen: 0,
    reported: { eol: null, mass: null, collapsed: collapsed ? 1 : null },
    estimate: null,
  };
}

const view: MapView = {
  map_id: "00".repeat(16),
  name: "Home",
  homes: [HOME],
  systems: [card(JITA), card(NEXT), card(HOME, { home: true })],
  connections: [
    link(JITA, NEXT, true),
    link(NEXT, HOME, false),
  ],
  selected: null,
  removal: null,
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

  test("each connection edge carries its whole line, for its countdown", () => {
    const { edges } = flowGraph(view, null);

    for (const e of edges) {
      expect(e.type).toBe("connection");
      expect(e.data?.line.id).toBe(e.id);
    }
  });

  test("the selected system stays selected across updates", () => {
    const { nodes } = flowGraph(view, NEXT);

    expect(nodes.filter((n) => n.selected).map((n) => n.id)).toEqual([
      String(NEXT),
    ]);
  });
});

describe("withOutline", () => {
  test("outlines just the hovered connection and its far system", () => {
    const graph = flowGraph(view, null);
    const { nodes, edges } = withOutline(graph.nodes, graph.edges, {
      connection: `${NEXT}:${HOME}`,
      system: NEXT,
    });

    expect(nodes.filter((n) => n.class === "outlined").map((n) => n.id)).toEqual([
      String(NEXT),
    ]);
    const outlined = edges.filter((e) => String(e.class).split(" ").includes("outlined"));
    expect(outlined.map((e) => e.id)).toEqual([`${NEXT}:${HOME}`]);
    expect(nodes.find((n) => n.id === String(NEXT))!.position).toEqual(
      graph.nodes.find((n) => n.id === String(NEXT))!.position,
    );
  });

  test("keeps a collapsed connection's own class", () => {
    const graph = flowGraph(view, null);
    const { edges } = withOutline(graph.nodes, graph.edges, {
      connection: `${JITA}:${NEXT}`,
      system: JITA,
    });

    expect(edges[0].class).toBe("collapsed outlined");
  });

  test("outlines nothing when nothing is hovered", () => {
    const graph = flowGraph(view, null);
    const { nodes, edges } = withOutline(graph.nodes, graph.edges, null);

    expect(nodes.some((n) => n.class === "outlined")).toBe(false);
    expect(edges.map((e) => e.class)).toEqual(graph.edges.map((e) => e.class));
  });
});

describe("withRemoval", () => {
  const classes = (c: unknown) => String(c ?? "").split(" ").filter(Boolean);

  test("strikes out what a removal takes and marks a pin left alone", () => {
    const graph = flowGraph(view, null);
    const { nodes, edges } = withRemoval(graph.nodes, graph.edges, {
      connection: `${NEXT}:${HOME}`,
      from: HOME,
      to: NEXT,
      sig_id: null,
      systems: [NEXT],
      connections: [`${JITA}:${NEXT}`, `${NEXT}:${HOME}`],
      lone_pins: [JITA],
      keep: null,
      paste: null,
    });

    const node = (id: number) => classes(nodes.find((n) => n.id === String(id))!.class);
    expect(node(NEXT)).toEqual(["removing"]);
    expect(node(JITA)).toEqual(["lone-pin"]);
    expect(node(HOME)).toEqual([]);
    const collapsed = edges.find((e) => e.id === `${JITA}:${NEXT}`)!;
    expect(classes(collapsed.class)).toEqual(["collapsed", "removing"]);
  });

  test("keeps an outline, and clears the marks when the preview ends", () => {
    const graph = flowGraph(view, null);
    const outlined = withOutline(graph.nodes, graph.edges, {
      connection: `${NEXT}:${HOME}`,
      system: NEXT,
    });
    const removing = withRemoval(outlined.nodes, outlined.edges, {
      connection: `${NEXT}:${HOME}`,
      from: HOME,
      to: NEXT,
      sig_id: null,
      systems: [NEXT],
      connections: [`${NEXT}:${HOME}`],
      lone_pins: [],
      keep: null,
      paste: null,
    });
    const next = removing.nodes.find((n) => n.id === String(NEXT))!;
    expect(classes(next.class)).toEqual(["outlined", "removing"]);

    const ended = withRemoval(removing.nodes, removing.edges, null);
    expect(classes(ended.nodes.find((n) => n.id === String(NEXT))!.class)).toEqual([
      "outlined",
    ]);
    expect(ended.edges.map((e) => e.class)).toEqual(outlined.edges.map((e) => e.class));

    // An outline that moves keeps the removal's marks.
    const moved = withOutline(removing.nodes, removing.edges, null);
    expect(classes(moved.nodes.find((n) => n.id === String(NEXT))!.class)).toEqual([
      "removing",
    ]);
  });
});

describe("withCharacters", () => {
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
      stale: false,
    };
    const { nodes } = flowGraph(view, null);
    const placed = withCharacters(nodes, new Map([[HOME, [arr]]]));
    const home = placed.find((n) => n.id === String(HOME))!;
    expect(home.data.characters).toEqual([arr]);
    expect(home.position).toEqual(nodes.find((n) => n.id === String(HOME))!.position);
    expect(placed.find((n) => n.id === String(JITA))!.data.characters).toEqual([]);
  });
});
