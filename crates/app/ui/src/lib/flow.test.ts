import { describe, expect, test } from "vitest";
import type {
  ConnectionLine,
  DeadEnds,
  MapView,
  PresenceEntry,
  SystemCard,
  UnknownSystem,
} from "./bindings";
import {
  drawnMap,
  flowGraph,
  keepMeasured,
  withCharacters,
  withImports,
  withKills,
  withLeaving,
  withMarks,
  withOutline,
  withKept,
  withRemoval,
  withRoute,
  type ConnectionPath,
  type GroupNode,
  type MapEdge,
  type MapNode,
  type SystemNode,
} from "./flow";
import { Motion } from "./motion";
import { treePicture } from "./tree";
import { withoutExpired } from "./unknown";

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
    hub: false,
    import_only: false,
    signatures: [],
    offered_for_removal: null,
    ...extra,
  };
}

function link(a: number, b: number, collapsed: boolean): ConnectionLine {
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
    collapsed,
    a_wormhole: end(a),
    b_wormhole: end(b),
    first_seen: 0,
    reported: { eol: null, mass: null, collapsed: collapsed ? 1 : null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    overridden_size: null,
    warning: false,
    eve_scout_entry: null,
  };
}

const view: MapView = {
  map_id: "00".repeat(16),
  name: "Home",
  homes: [HOME],
  may_edit_homes: true,
  systems: [card(JITA), card(NEXT), card(HOME, { home: true })],
  connections: [
    link(JITA, NEXT, true),
    link(NEXT, HOME, false),
  ],
  unknowns: [],
  has_hidden_chains: false,
  selected: null,
  picks: 0,
  followed: null,
  removal: null,
  prompts: [],
  classes: [],
  sizes: [],
  dead_ends: [],
  kept_chains: [],
  eve_scout_import: { on: true, changed_at: null },
};

/** `v` as the map draws it with the tree, left to right. */
function drawn(
  v: MapView,
  selected: number | null = null,
  openUnknown: string | null = null,
  now = 0,
  groups: DeadEnds[] = [],
) {
  const map = drawnMap({ view: withoutExpired(v, now), groups });
  return flowGraph(map, treePicture(map, "left-to-right"), selected, openUnknown);
}

describe("flowGraph", () => {
  test("every system is a card nobody can drag or connect by hand", () => {
    const { nodes } = drawn(view, null);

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
    const { nodes } = drawn(view, null);
    const x = (id: number) => nodes.find((n) => n.id === String(id))!.position.x;

    expect(x(HOME)).toBeLessThan(x(NEXT));
    expect(x(NEXT)).toBeLessThan(x(JITA));
  });

  test("connections run away from home and show whether they are collapsed", () => {
    const edges = drawn(view, null).edges as ConnectionPath[];

    expect(
      edges.map((e) => [e.source, e.target, e.data?.collapsed]),
    ).toEqual([
      [String(NEXT), String(JITA), true],
      [String(HOME), String(NEXT), false],
    ]);
    expect(edges[0].class).toContain("collapsed");
    expect(edges[1].class ?? "").not.toContain("collapsed");
  });

  test("cards and lines are drawn as the picture has them", () => {
    const map = drawnMap({ view, groups: [] });
    const line = {
      id: `${NEXT}:${HOME}`,
      source: String(NEXT),
      target: String(HOME),
      route: { from: { x: 1, y: 2 }, curves: [{ c1: { x: 3, y: 4 }, c2: { x: 5, y: 6 }, to: { x: 7, y: 8 } }] },
      label: { x: 4, y: 5, shift: [-50, 0] as const },
      dashed: true,
    };
    const { nodes, edges } = flowGraph(map, {
      cards: { [HOME]: { x: 10, y: 20 }, [NEXT]: { x: 30, y: 40 } },
      lines: [line],
    });

    expect(nodes.map((n) => [n.id, n.position])).toEqual([
      [String(NEXT), { x: 30, y: 40 }],
      [String(HOME), { x: 10, y: 20 }],
    ]);
    const [edge] = edges as ConnectionPath[];
    expect([edge.source, edge.target]).toEqual([line.source, line.target]);
    expect(edge.data).toMatchObject({ route: line.route, label: line.label });
    expect(edge.class).toBe("cross-link");
  });

  test("a card or line of the picture that the map no longer has isn't drawn", () => {
    const before = drawnMap({ view, groups: [] });
    const now = { ...before, systems: [card(HOME, { home: true }), card(NEXT)], connections: [link(NEXT, HOME, false)] };
    const { nodes, edges } = flowGraph(now, treePicture(before, "left-to-right"));

    expect(nodes.map((n) => n.id)).toEqual([String(HOME), String(NEXT)]);
    expect(edges.map((e) => e.id)).toEqual([`${NEXT}:${HOME}`]);
  });

  test("the tree is told of pins and of the systems in a folded group (#745 D43)", () => {
    const [LOW, HUB, PINNED] = [31000001, 31000002, 31000003];
    const group = { hub: HUB, systems: [JITA], hs: 1, ls: 0, ns: 0, wh: 0 };
    const systems = [card(LOW), card(LOW + 10), card(HUB), card(PINNED, { pinned: true })];
    const connections = [link(LOW, LOW + 10, false)];
    const { nodes } = drawn({ ...view, homes: [], systems, connections }, null, null, 0, [group]);

    const y = (id: number) => nodes.find((n) => n.id === String(id))!.position.y;
    expect(y(PINNED)).toBeLessThan(y(HUB));
    expect(y(HUB)).toBeLessThan(y(LOW));
  });

  test("a folded group is one card past its hub, on a line nobody can click", () => {
    const group = { hub: NEXT, systems: [], hs: 1, ls: 0, ns: 0, wh: 2 };
    const { nodes, edges } = drawn(view, null, null, 0, [group]);
    const node = nodes.find((n) => n.type === "deadEnds") as GroupNode;
    const x = (id: string) => nodes.find((n) => n.id === id)!.position.x;

    expect(node.id).toBe(`group:${NEXT}`);
    expect(node.data.group).toBe(group);
    expect(node.draggable).toBe(false);
    expect(x(node.id)).toBeGreaterThan(x(String(NEXT)));
    const line = edges.find((e) => e.type === "deadEnds")!;
    expect([line.source, line.target]).toEqual([String(NEXT), node.id]);
    expect(line.selectable).toBe(false);
  });

  test("each connection edge carries its whole line, for its countdown", () => {
    const edges = drawn(view, null).edges as ConnectionPath[];

    for (const e of edges) {
      expect(e.type).toBe("connection");
      expect(e.data?.line.id).toBe(e.id);
    }
  });

  test("the selected system stays selected across updates", () => {
    const { nodes } = drawn(view, NEXT);

    expect(nodes.filter((n) => n.selected).map((n) => n.id)).toEqual([
      String(NEXT),
    ]);
  });
});

describe("unknown systems", () => {
  const ghostAt: UnknownSystem = {
    system: NEXT,
    sig_id: "ABC-123",
    hole_type: null,
    inferred_hole_type: null,
    class: null,
    class_inferred: false,
    class_given: false,
    first_seen: 0,
    expires_at: 1000,
    reported: { eol: null, mass: null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    possible_hole_types: [],
    no_type_fits: false,
    overridden_class: null,
    overridden_size: null,
    warning: false,
  };
  const ghostView: MapView = {
    ...view,
    unknowns: [ghostAt],
  };
  const ghostKey = `${NEXT}/ABC-123`;
  const ghosts = <N extends { type?: string }>(nodes: N[]) =>
    nodes.filter((n) => n.type === "unknown");

  test("each one is a ghost card beside its system that nobody can drag", () => {
    const { nodes } = drawn(ghostView, null);

    const [ghost] = ghosts(nodes);
    expect(ghosts(nodes)).toHaveLength(1);
    expect(ghost.data).toEqual({ unknown: ghostAt });
    expect(ghost.draggable).toBe(false);
    expect(ghost.connectable).toBe(false);
    const next = nodes.find((n) => n.id === String(NEXT))!;
    expect(ghost.position.x).toBeGreaterThan(next.position.x);
  });

  test("its line runs from its system and is not a connection", () => {
    const { nodes, edges } = drawn(ghostView, null);

    const lines = edges.filter((e) => e.type === "unknown");
    const [ghost] = ghosts(nodes);
    expect(lines.map((e) => [e.source, e.target])).toEqual([[String(NEXT), ghost.id]]);
    expect(lines[0].selectable).toBe(false);
    expect(edges.filter((e) => e.type === "connection")).toHaveLength(2);
  });

  test("an expired one has no ghost card and no line, while its system keeps its connections", () => {
    const { nodes, edges } = drawn(ghostView, null, null, 1000);

    expect(ghosts(nodes)).toEqual([]);
    expect(edges.filter((e) => e.type === "unknown")).toEqual([]);
    expect(edges.filter((e) => e.type === "connection")).toHaveLength(2);
  });

  test("is shown until the moment it expires", () => {
    expect(ghosts(drawn(ghostView, null, null, 999).nodes)).toHaveLength(1);
  });

  test("one whose row is open is outlined beside the selected system", () => {
    const { nodes } = drawn(ghostView, NEXT, ghostKey);

    const selected = nodes.filter((n) => n.selected);
    expect(selected.map((n) => n.type)).toEqual(["system", "unknown"]);
    expect(selected[0].id).toBe(String(NEXT));
  });

  test("its card takes no focus, and a click on it leaves what is selected (#731)", () => {
    const [ghost] = ghosts(drawn(ghostView, null).nodes);

    expect(ghost.focusable).toBe(false);
    expect(ghost.selectable).toBe(false);
  });

  test("its line lies under the connections', which get the clicks where they run together", () => {
    const { edges } = drawn(ghostView, null);

    expect(edges.map((e) => e.type)).toEqual(["unknown", "connection", "connection"]);
  });

  test("a removal that takes its system strikes it out too", () => {
    const graph = drawn(ghostView, null);
    const { nodes, edges } = withRemoval(graph.nodes, graph.edges, {
      connection: `${NEXT}:${HOME}`,
      from: HOME,
      to: NEXT,
      sig_id: null,
      systems: [NEXT],
      connections: [`${NEXT}:${HOME}`],
      lone_pins: [],
      keep: null,
      paste: null,
      repoint: null,
      trigger: { kind: "Connection", connection: "1:2" },
    });

    expect(ghosts(nodes)[0].class).toBe("removing");
    expect(edges.find((e) => e.type === "unknown")!.class).toBe("removing");
  });

  test("characters, kills and outlines leave it alone", () => {
    const graph = drawn(ghostView, null);
    const placed = withKills(
      withCharacters(graph.nodes, new Map()),
      new Map([[NEXT, { system_id: NEXT, count: 1, latest_at: 5, newest: [] }]]),
    );
    const outlined = withOutline(placed, graph.edges, {
      connection: `${NEXT}:${HOME}`,
      system: NEXT,
    });

    const [ghost] = ghosts(outlined.nodes);
    expect(ghost.data).toEqual({ unknown: ghostAt });
    expect(ghost.class ?? "").toBe("");
  });
});

describe("withOutline", () => {
  test("outlines just the hovered connection and its far system", () => {
    const graph = drawn(view, null);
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
    const graph = drawn(view, null);
    const { edges } = withOutline(graph.nodes, graph.edges, {
      connection: `${JITA}:${NEXT}`,
      system: JITA,
    });

    expect(edges[0].class).toBe("collapsed outlined");
  });

  test("outlines nothing when nothing is hovered", () => {
    const graph = drawn(view, null);
    const { nodes, edges } = withOutline(graph.nodes, graph.edges, null);

    expect(nodes.some((n) => n.class === "outlined")).toBe(false);
    expect(edges.map((e) => e.class)).toEqual(graph.edges.map((e) => e.class));
  });
});

describe("withKept", () => {
  test("dims all of a chain that nothing anchors, and only that", () => {
    const ghost = { system: JITA, sig_id: "ABC-123" } as UnknownSystem;
    const apart = 31000100;
    const graph = drawn({
      ...view,
      systems: [...view.systems, card(apart)],
      unknowns: [ghost],
    });
    const chain = { systems: [JITA, NEXT, HOME], by: { kind: "Wait", hides_at: 0 } as const };
    const kept = withKept(graph.nodes, graph.edges, [chain]);

    const dimmed = (n: { class?: unknown }) => String(n.class ?? "").split(" ").includes("kept");
    expect(kept.nodes.filter((n) => !dimmed(n)).map((n) => n.id)).toEqual([String(apart)]);
    expect(kept.edges).toHaveLength(3);
    expect(kept.edges.every(dimmed)).toBe(true);
    // Labels are drawn apart from their lines.
    expect(kept.edges.every((e) => e.data!.kept)).toBe(true);

    const anchored = withKept(kept.nodes, kept.edges, []);
    expect([...anchored.nodes, ...anchored.edges].some(dimmed)).toBe(false);
    expect(anchored.edges.some((e) => e.data!.kept)).toBe(false);
  });

  test("the topmost card of each says why, whatever kind of card that is", () => {
    const by = { kind: "Wait", hides_at: 0 } as const;
    const node = (type: string, id: string, x: number, y: number, data: object) =>
      ({ type, id, position: { x, y }, data }) as MapNode;
    const system = (id: number, x: number, y: number) => node("system", String(id), x, y, { card: { id } });
    const nodes = [
      system(1, 0, 50),
      node("unknown", "unknown:2/ABC-123", 200, 40, { unknown: { system: 2 } }),
      system(2, 0, 100),
      system(3, 90, 300),
      system(4, 0, 300),
      node("deadEnds", "group:4", 200, 280, { group: { hub: 4, systems: [5, 6] } }),
      system(7, 0, 0),
    ];
    const saying = (...chains: number[][]) =>
      withKept(nodes, [], chains.map((systems) => ({ systems, by })))
        .nodes.filter((n) => n.data.keptBy === by)
        .map((n) => n.id);
    expect(saying([1, 2], [3], [4, 5, 6])).toEqual(["unknown:2/ABC-123", "3", "group:4"]);
    expect(saying([3, 4]), "the first of two at the same height").toEqual(["4"]);
    expect(saying([8]), "none of its cards is drawn yet").toEqual([]);
  });
});

describe("withRemoval", () => {
  const classes = (c: unknown) => String(c ?? "").split(" ").filter(Boolean);

  test("strikes out what a removal takes and marks a pin left alone", () => {
    const graph = drawn(view, null);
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
      repoint: null,
      trigger: { kind: "Connection", connection: "1:2" },
    });

    const node = (id: number) => classes(nodes.find((n) => n.id === String(id))!.class);
    expect(node(NEXT)).toEqual(["removing"]);
    expect(node(JITA)).toEqual(["lone-pin"]);
    expect(node(HOME)).toEqual([]);
    const collapsed = edges.find((e) => e.id === `${JITA}:${NEXT}`)!;
    expect(classes(collapsed.class)).toEqual(["collapsed", "removing"]);
  });

  test("a folded group goes with any of its dead ends", () => {
    const group = { hub: NEXT, systems: [40, 41], hs: 2, ls: 0, ns: 0, wh: 0 };
    const graph = drawn(view, null, null, 0, [group]);
    const preview = (systems: number[]) =>
      withRemoval(graph.nodes, graph.edges, {
        connection: `${NEXT}:${HOME}`,
        from: HOME,
        to: NEXT,
        sig_id: null,
        systems,
        connections: [],
        lone_pins: [],
        keep: null,
        paste: null,
        repoint: null,
        trigger: { kind: "Connection", connection: "1:2" },
      });
    const id = `group:${NEXT}`;

    const taken = preview([41]);
    expect(classes(taken.nodes.find((n) => n.id === id)!.class)).toEqual(["removing"]);
    expect(classes(taken.edges.find((e) => e.id === id)!.class)).toEqual(["removing"]);
    const kept = preview([JITA]);
    expect(classes(kept.nodes.find((n) => n.id === id)!.class)).toEqual([]);
  });

  test("keeps an outline, and clears the marks when the preview ends", () => {
    const graph = drawn(view, null);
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
      repoint: null,
      trigger: { kind: "Connection", connection: "1:2" },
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

describe("withRoute", () => {
  const none = { cards: new Set<string>(), lines: new Map<string, string>(), exits: new Map(), pointed: null };
  const marks = {
    cards: new Set([String(HOME), String(NEXT)]),
    lines: new Map([[`${NEXT}:${HOME}`, String(NEXT)]]),
    exits: new Map([[String(NEXT), ["7 gates → 1DQ1-A"]]]),
    pointed: String(NEXT),
  };
  const marked = (items: { id: string; class?: unknown }[], name: string) =>
    items.filter((i) => String(i.class).split(" ").includes(name)).map((i) => i.id);
  const exits = (nodes: MapNode[]) =>
    nodes.flatMap((n) => (n.type !== "unknown" && n.data.exits?.length ? [[n.id, n.data.exits]] : []));

  test("marks the route's cards and lines without moving them, and clears them", () => {
    const graph = drawn(view, null);
    const { nodes, edges } = withRoute(graph.nodes, graph.edges, marks);

    expect(marked(nodes, "on-route").sort()).toEqual([String(NEXT), String(HOME)].sort());
    expect(marked(nodes, "pointed")).toEqual([String(NEXT)]);
    expect(marked(edges, "on-route")).toEqual([`${NEXT}:${HOME}`]);
    expect(exits(nodes)).toEqual([[String(NEXT), ["7 gates → 1DQ1-A"]]]);
    expect(nodes.map((n) => n.position)).toEqual(graph.nodes.map((n) => n.position));

    const cleared = withRoute(nodes, edges, none);
    expect(marked([...cleared.nodes, ...cleared.edges], "on-route")).toEqual([]);
    expect(marked(cleared.nodes, "pointed")).toEqual([]);
    expect(exits(cleared.nodes)).toEqual([]);
  });

  test("tells a line flown to its source from one flown to its target", () => {
    const graph = drawn(view, null);
    const id = `${NEXT}:${HOME}`;
    const { source, target } = graph.edges.find((e) => e.id === id)!;
    const against = (to: string) =>
      marked(withRoute(graph.nodes, graph.edges, { ...none, lines: new Map([[id, to]]) }).edges, "backwards");

    expect(against(target)).toEqual([]);
    expect(against(source)).toEqual([id]);
  });

  test("marks a group card, its line and its tag", () => {
    const group = { hub: NEXT, systems: [1, 2], hs: 1, ls: 0, ns: 0, wh: 1 };
    const graph = drawn(view, null, null, 0, [group]);
    const id = `group:${NEXT}`;
    const { nodes, edges } = withRoute(graph.nodes, graph.edges, {
      cards: new Set([id]),
      lines: new Map([[id, id]]),
      exits: new Map([[id, ["1 gate → Jita"]]]),
      pointed: null,
    });

    expect(marked(nodes, "on-route")).toEqual([id]);
    expect(marked(edges, "on-route")).toEqual([id]);
    expect(exits(nodes)).toEqual([[id, ["1 gate → Jita"]]]);
  });
});

describe("withKills", () => {
  const kills = new Map([
    [HOME, { system_id: HOME, count: 2, latest_at: 50, newest: [] }],
    [JITA, { system_id: JITA, count: 3, latest_at: 70, newest: [] }],
  ]);

  test("puts each system's kills on its card without moving it", () => {
    const { nodes } = drawn(view, null);
    const placed = withKills(nodes, kills) as SystemNode[];
    const on = (id: number) => placed.find((n) => n.id === String(id))!.data.kills;

    expect(on(HOME)).toEqual({ count: 2, latest_at: 50 });
    expect(on(NEXT)).toBeNull();
    expect(placed.map((n) => n.position)).toEqual(nodes.map((n) => n.position));

    const cleared = withKills(placed, new Map()) as SystemNode[];
    expect(cleared.every((n) => n.data.kills === null)).toBe(true);
  });

  test("a folded group has its systems' total", () => {
    const group = { hub: NEXT, systems: [HOME, JITA, 1], hs: 1, ls: 0, ns: 0, wh: 2 };
    const { nodes } = drawn(view, null, null, 0, [group]);
    const placed = withKills(nodes, kills);
    const node = placed.find((n) => n.type === "deadEnds") as GroupNode;

    expect(node.data).toEqual({ group, kills: { count: 5, latest_at: 70 } });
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
      location_hidden: false,
      ship_hidden: false,
      last_heard_at: 5,
      stale: false,
    };
    const { nodes } = drawn(view, null);
    const placed = withCharacters(nodes, new Map([[HOME, [arr]]]));
    const system = (id: number) => placed.find((n) => n.id === String(id)) as SystemNode;
    expect(system(HOME).data.characters).toEqual([arr]);
    expect(system(HOME).position).toEqual(
      nodes.find((n) => n.id === String(HOME))!.position,
    );
    expect(system(JITA).data.characters).toEqual([]);
  });
});

describe("withImports", () => {
  const THERA = 31000005;
  const DEAD_END = 30002187;
  const imported = (a: number, b: number, entry: string): ConnectionLine => ({
    ...link(a, b, false),
    eve_scout_entry: entry,
  });
  const map: MapView = {
    ...view,
    systems: [
      card(HOME, { home: true }),
      card(NEXT),
      card(THERA, { hub: true }),
      card(DEAD_END, { import_only: true }),
    ],
    connections: [
      link(NEXT, HOME, false),
      imported(NEXT, THERA, "7"),
      imported(DEAD_END, THERA, "8"),
    ],
  };
  const classesOf = (selected: number | null) => {
    const g = drawn(map, selected);
    const marked = withImports(g.nodes, g.edges, selected);
    const node = (id: number) =>
      String(marked.nodes.find((n) => n.id === String(id))!.class ?? "").split(" ");
    const edge = (id: string) =>
      String(marked.edges.find((e) => e.id === id)!.class ?? "").split(" ");
    return { node, edge };
  };

  test("imports, hubs and import-only systems are marked as Rust says", () => {
    const { node, edge } = classesOf(null);

    expect(edge(`${NEXT}:${THERA}`)).toContain("imported");
    expect(edge(`${DEAD_END}:${THERA}`)).toContain("imported");
    expect(edge(`${NEXT}:${HOME}`)).not.toContain("imported");
    expect(node(THERA)).toContain("hub");
    expect(node(THERA)).not.toContain("import-only");
    expect(node(DEAD_END)).toContain("import-only");
    expect(node(NEXT)).not.toContain("import-only");
    expect(node(HOME)).not.toContain("hub");
  });

  test("selecting a hub brings its whole fan forward", () => {
    const { node, edge } = classesOf(THERA);

    expect(node(DEAD_END)).toContain("near-selected");
    expect(node(NEXT)).toContain("near-selected");
    expect(edge(`${DEAD_END}:${THERA}`)).toContain("near-selected");
    expect(edge(`${NEXT}:${THERA}`)).toContain("near-selected");
    expect(node(HOME)).not.toContain("near-selected");
    expect(edge(`${NEXT}:${HOME}`)).not.toContain("near-selected");
  });

  test("selecting a hub brings its folded dead ends' card forward too", () => {
    const group = { hub: THERA, systems: [DEAD_END], hs: 1, ls: 0, ns: 0, wh: 0 };
    const rest = { ...map, systems: map.systems.slice(0, 3), connections: map.connections.slice(0, 2) };
    const g = drawn(rest, THERA, null, 0, [group]);
    const marked = withImports(g.nodes, g.edges, THERA);
    const id = `group:${THERA}`;

    expect(marked.nodes.find((n) => n.id === id)!.class).toContain("near-selected");
    expect(marked.edges.find((e) => e.id === id)!.class).toContain("near-selected");
    const none = withImports(g.nodes, g.edges, null);
    expect(none.nodes.find((n) => n.id === id)!.class ?? "").not.toContain("near-selected");
  });

  test("a line's label comes forward with it next to the selection", () => {
    const g = drawn(map, THERA);
    const marked = withImports(g.nodes, g.edges, THERA);
    const near = (id: string) => {
      const e = marked.edges.find((e) => e.id === id)!;
      return e.type === "connection" && e.data!.nearSelected;
    };

    expect(near(`${NEXT}:${THERA}`)).toBe(true);
    expect(near(`${NEXT}:${HOME}`)).toBe(false);
  });

  test("with nothing selected nothing is near the selection", () => {
    const { node, edge } = classesOf(null);

    expect(node(DEAD_END)).not.toContain("near-selected");
    expect(edge(`${DEAD_END}:${THERA}`)).not.toContain("near-selected");
  });

  test("keeps the classes already there", () => {
    const g = drawn({ ...map, connections: [...map.connections, link(DEAD_END, NEXT, true)] }, null);
    const marked = withImports(g.nodes, g.edges, null);

    expect(marked.edges.find((e) => e.id === `${DEAD_END}:${NEXT}`)!.class).toContain(
      "collapsed",
    );
  });
});

describe("keepMeasured", () => {
  // Svelte Flow draws a line only between cards it has measured, and a
  // card laid out again is a new node: without its size it would lose its
  // lines until measured again, a flicker on every push.
  test("a card laid out again keeps the size it was measured at; a new one has none", () => {
    const before = drawn(view, null).nodes.map((n) =>
      n.id === String(HOME) ? { ...n, measured: { width: 168, height: 64 } } : n,
    );
    const after = keepMeasured(drawn(view, null).nodes, before);
    expect(after.find((n) => n.id === String(HOME))!.measured).toEqual({ width: 168, height: 64 });
    expect(after.find((n) => n.id === String(JITA))!.measured).toBeUndefined();
  });
});

describe("withLeaving", () => {
  const without = { ...view, systems: [card(NEXT), card(HOME, { home: true })], connections: [link(NEXT, HOME, false)] };
  const scene = (v: MapView) => ({ map: v, picture: treePicture(drawnMap({ view: v, groups: [] }), "left-to-right") });
  const motion = Motion.still(scene(view)).update(scene(without), 0);
  const [before, after] = [drawn(view, JITA), drawn(without)];
  const ids = (of: { id: string }[]) => of.map((n) => n.id).sort();

  test("what has left the map stays while it fades, out of reach", () => {
    const g = withLeaving(after.nodes, after.edges, before, motion.at(100));
    expect(ids(g.nodes)).toEqual(ids(before.nodes));
    expect(ids(g.edges)).toEqual(ids(before.edges));
    const gone = g.nodes.find((n) => n.id === String(JITA))!;
    expect(gone).toMatchObject({ selected: false, focusable: false, domAttributes: { inert: true } });
    expect(gone.class).toContain("leaving");
    expect(gone.position).toEqual(before.nodes.find((n) => n.id === String(JITA))!.position);
    expect(g.edges.find((e) => e.id === `${JITA}:${NEXT}`)!.class).toBe("collapsed leaving");
    expect(g.nodes.find((n) => n.id === String(HOME))!.class ?? "").not.toContain("leaving");
    // Also when the map is drawn again meanwhile.
    expect(withLeaving(after.nodes, after.edges, g, motion.at(200))).toEqual(g);
  });

  test("it goes once it has faded, or when nothing plays", () => {
    for (const moving of [motion.at(300), null]) {
      const g = withLeaving(after.nodes, after.edges, before, moving);
      expect(g).toEqual({ nodes: after.nodes, edges: after.edges });
    }
  });
});

test("withMarks marks these cards and lines, and nothing else", () => {
  const g = drawn(view);
  const marked = withMarks(g.nodes, g.edges, new Set([String(JITA), `${JITA}:${NEXT}`]));
  const classOf = (of: (MapNode | MapEdge)[], id: string | number) => of.find((n) => n.id === String(id))!.class;
  expect(classOf(marked.nodes, JITA)).toBe("marked");
  expect(classOf(marked.nodes, HOME)).toBe("");
  expect(classOf(marked.edges, `${JITA}:${NEXT}`)).toBe("collapsed marked");
  expect(classOf(marked.edges, `${NEXT}:${HOME}`)).toBe("");
  const cleared = withMarks(marked.nodes, marked.edges, new Set());
  expect(classOf(cleared.nodes, JITA)).toBe("");
  expect(classOf(cleared.edges, `${JITA}:${NEXT}`)).toBe("collapsed");
});
