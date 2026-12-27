import { Position } from "@xyflow/svelte";
import { describe, expect, test } from "vitest";
import type {
  ConnectionLine,
  MapView,
  PresenceEntry,
  SystemCard,
  UnknownSystem,
} from "./bindings";
import {
  flowGraph,
  keepMeasured,
  withCharacters,
  withImports,
  withKills,
  withOutline,
  withRemoval,
  withRoute,
  type ConnectionPath,
  type GroupNode,
  type MapNode,
  type SystemNode,
} from "./flow";
import { LABEL_BOX, labelSpot } from "./labelSpot";
import { CARD } from "./layout";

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
    can_remove: false,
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
  selected: null,
  picks: 0,
  followed: null,
  removal: null,
  prompts: [],
  classes: [],
  sizes: [],
  dead_ends: [],
  eve_scout_import: { on: true, changed_at: null },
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
    const edges = flowGraph(view, null).edges as ConnectionPath[];

    expect(
      edges.map((e) => [e.source, e.target, e.data?.collapsed]),
    ).toEqual([
      [String(NEXT), String(JITA), true],
      [String(HOME), String(NEXT), false],
    ]);
    expect(edges[0].class).toContain("collapsed");
    expect(edges[1].class ?? "").not.toContain("collapsed");
  });

  test("a folded group is one card past its hub, on a line nobody can click", () => {
    const group = { hub: NEXT, systems: [], hs: 1, ls: 0, ns: 0, wh: 2 };
    const { nodes, edges } = flowGraph(view, null, null, undefined, [group]);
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
    const edges = flowGraph(view, null).edges as ConnectionPath[];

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
    const { nodes } = flowGraph(ghostView, null);

    const [ghost] = ghosts(nodes);
    expect(ghosts(nodes)).toHaveLength(1);
    expect(ghost.data).toEqual({ unknown: ghostAt });
    expect(ghost.draggable).toBe(false);
    expect(ghost.connectable).toBe(false);
    const next = nodes.find((n) => n.id === String(NEXT))!;
    expect(ghost.position.x).toBeGreaterThan(next.position.x);
  });

  test("its line runs from its system and is not a connection", () => {
    const { nodes, edges } = flowGraph(ghostView, null);

    const lines = edges.filter((e) => e.type === "unknown");
    const [ghost] = ghosts(nodes);
    expect(lines.map((e) => [e.source, e.target])).toEqual([[String(NEXT), ghost.id]]);
    expect(lines[0].selectable).toBe(false);
    expect(edges.filter((e) => e.type === "connection")).toHaveLength(2);
  });

  test("an expired one has no ghost card and no line, while its system keeps its connections", () => {
    const { nodes, edges } = flowGraph(ghostView, null, null, 1000);

    expect(ghosts(nodes)).toEqual([]);
    expect(edges.filter((e) => e.type === "unknown")).toEqual([]);
    expect(edges.filter((e) => e.type === "connection")).toHaveLength(2);
  });

  test("is shown until the moment it expires", () => {
    expect(ghosts(flowGraph(ghostView, null, null, 999).nodes)).toHaveLength(1);
  });

  test("an open one is outlined while the selected system stays selected", () => {
    const { nodes } = flowGraph(ghostView, HOME, ghostKey);

    const selected = nodes.filter((n) => n.selected);
    expect(selected.map((n) => n.type)).toEqual(["system", "unknown"]);
    expect(selected[0].id).toBe(String(HOME));
  });

  test("a removal that takes its system strikes it out too", () => {
    const graph = flowGraph(ghostView, null);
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
    const graph = flowGraph(ghostView, null);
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
    const graph = flowGraph(view, null, null, undefined, [group]);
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
    const graph = flowGraph(view, null);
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
    const graph = flowGraph(view, null);
    const id = `${NEXT}:${HOME}`;
    const { source, target } = graph.edges.find((e) => e.id === id)!;
    const against = (to: string) =>
      marked(withRoute(graph.nodes, graph.edges, { ...none, lines: new Map([[id, to]]) }).edges, "backwards");

    expect(against(target)).toEqual([]);
    expect(against(source)).toEqual([id]);
  });

  test("marks a group card, its line and its tag", () => {
    const group = { hub: NEXT, systems: [1, 2], hs: 1, ls: 0, ns: 0, wh: 1 };
    const graph = flowGraph(view, null, null, undefined, [group]);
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
    const { nodes } = flowGraph(view, null);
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
    const { nodes } = flowGraph(view, null, null, undefined, [group]);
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
    const { nodes } = flowGraph(view, null);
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
    const g = flowGraph(map, selected);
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
    const g = flowGraph(rest, THERA, null, undefined, [group]);
    const marked = withImports(g.nodes, g.edges, THERA);
    const id = `group:${THERA}`;

    expect(marked.nodes.find((n) => n.id === id)!.class).toContain("near-selected");
    expect(marked.edges.find((e) => e.id === id)!.class).toContain("near-selected");
    const none = withImports(g.nodes, g.edges, null);
    expect(none.nodes.find((n) => n.id === id)!.class ?? "").not.toContain("near-selected");
  });

  test("a line's label comes forward with it next to the selection", () => {
    const g = flowGraph(map, THERA);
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
    const g = flowGraph({ ...map, connections: [...map.connections, link(DEAD_END, NEXT, true)] }, null);
    const marked = withImports(g.nodes, g.edges, null);

    expect(marked.edges.find((e) => e.id === `${DEAD_END}:${NEXT}`)!.class).toContain(
      "collapsed",
    );
  });
});

describe("label ends (#255)", () => {
  const A = 31000001;
  const B = 31000002;
  const C = 31000003;
  // HOME — NEXT, and NEXT a hub out to A, B and C.
  const hubView: MapView = {
    ...view,
    systems: [card(HOME, { home: true }), card(NEXT), card(A), card(B), card(C)],
    connections: [
      link(HOME, NEXT, false),
      link(NEXT, A, false),
      link(NEXT, B, false),
      link(NEXT, C, false),
    ],
  };
  const labelEnds = (v: MapView) =>
    Object.fromEntries(
      flowGraph(v, null).edges.map((e) => [
        e.id,
        (e as ConnectionPath).data?.labelPlace,
      ]),
    );

  test("a connection's label goes to the end with fewer lines", () => {
    const ends = labelEnds(hubView);
    // Every spoke leads away from the hub, to its own system's end.
    expect(ends[`${NEXT}:${A}`]).toBe("target");
    expect(ends[`${NEXT}:${B}`]).toBe("target");
    expect(ends[`${NEXT}:${C}`]).toBe("target");
    // HOME has one line, NEXT four.
    expect(ends[`${HOME}:${NEXT}`]).toBe("source");
  });

  test("with the same number of lines at both ends the label stays in the middle", () => {
    const pair = labelEnds({
      ...view,
      systems: [card(HOME, { home: true }), card(NEXT)],
      connections: [link(HOME, NEXT, false)],
    });
    expect(pair[`${HOME}:${NEXT}`]).toBeNull();
  });

  test("a line to an unknown system follows the same rule, the unknown system having one line", () => {
    const ghost: UnknownSystem = {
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
    const toGhost = `unknown:${NEXT}/ABC-123`;
    // NEXT, a hub, has the unknown system's line as its fifth.
    expect(labelEnds({ ...hubView, unknowns: [ghost] })[toGhost]).toBe("target");
    // And it counts at NEXT: HOME — NEXT is no longer a tie.
    const lone = {
      ...view,
      systems: [card(HOME, { home: true }), card(NEXT)],
      connections: [link(HOME, NEXT, false)],
    };
    expect(labelEnds({ ...lone, unknowns: [ghost] })[`${HOME}:${NEXT}`]).toBe("source");
    // A system whose only line is to its unknown system: a tie.
    const alone = { ...lone, connections: [], unknowns: [{ ...ghost, system: HOME }] };
    expect(labelEnds(alone)[`unknown:${HOME}/ABC-123`]).toBeNull();
  });

  test("labels that would share one side of a card stay in their lines' middles", () => {
    // HOME has two lines, each to a hub with more: both labels would sit
    // at HOME's right, on top of each other.
    const D = 31000004;
    const twoHubs: MapView = {
      ...hubView,
      systems: [...hubView.systems, card(D)],
      connections: [...hubView.connections, link(HOME, B, false), link(B, D, false)],
    };
    const ends = labelEnds(twoHubs);
    expect(ends[`${HOME}:${NEXT}`]).toBeNull();
    expect(ends[`${HOME}:${B}`]).toBeNull();
    // A label alone on its side of a card still goes there.
    expect(ends[`${NEXT}:${A}`]).toBe("target");
  });
});

describe("top to bottom", () => {
  const [A, B, C, D, E, HOME2] = [31000001, 31000002, 31000003, 31000004, 31000005, 31000006];
  const down = (v: MapView) => flowGraph(v, null, null, undefined, [], "top-to-bottom");
  const mapOf = (homes: number[], ids: number[], links: [number, number][]): MapView => ({
    ...view,
    homes,
    systems: ids.map((id) => card(id, { home: homes.includes(id) })),
    connections: links.map(([a, b]) => link(a, b, false)),
  });

  type Box = { what: string; left: number; right: number; top: number; bottom: number };

  /** Every card and every line's label, as wide as a label gets, as drawn. */
  function drawn(v: MapView): { cards: Box[]; labels: Box[] } {
    const { nodes, edges } = down(v);
    const at = new Map(nodes.map((n) => [n.id, n.position]));
    return {
      cards: nodes.map((n) => ({
        what: n.id,
        left: n.position.x,
        right: n.position.x + CARD.width,
        top: n.position.y,
        bottom: n.position.y + CARD.height,
      })),
      labels: (edges as ConnectionPath[]).map((e) => {
        const [from, to] = [at.get(e.source)!, at.get(e.target)!];
        const { x, y, shift } = labelSpot(
          {
            sourceX: from.x + CARD.width / 2,
            sourceY: from.y + CARD.height,
            sourcePosition: Position.Bottom,
            targetX: to.x + CARD.width / 2,
            targetY: to.y,
            targetPosition: Position.Top,
          },
          e.data!.labelPlace,
        );
        const [cx, cy] = [
          x + (shift[0] / 100) * LABEL_BOX.width,
          y + (shift[1] / 100) * LABEL_BOX.height,
        ];
        return {
          what: `label of ${e.id}`,
          left: cx - LABEL_BOX.width / 2,
          right: cx + LABEL_BOX.width / 2,
          top: cy - LABEL_BOX.height / 2,
          bottom: cy + LABEL_BOX.height / 2,
        };
      }),
    };
  }

  function overlaps(v: MapView): string[] {
    const { cards, labels } = drawn(v);
    const found: string[] = [];
    for (const [i, p] of labels.entries()) {
      for (const q of [...cards, ...labels.slice(i + 1)]) {
        if (p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom) {
          found.push(`${p.what} over ${q.what}`);
        }
      }
    }
    return found;
  }

  test("lines leave a card's bottom and enter the next one's top", () => {
    for (const n of down(view).nodes) {
      expect([n.sourcePosition, n.targetPosition]).toEqual([Position.Bottom, Position.Top]);
    }
    for (const n of flowGraph(view, null).nodes) {
      expect([n.sourcePosition, n.targetPosition]).toEqual([Position.Right, Position.Left]);
    }
  });

  test("a hub's fan has its labels side by side, clear of the cards", () => {
    const fan = [...Array(12).keys()].map((i) => 31000100 + i);
    expect(overlaps(mapOf([HOME], [HOME, ...fan], fan.map((id) => [HOME, id])))).toEqual([]);
    // Each card has as many lines as its hub, or more.
    const even = mapOf([HOME], [HOME, A, B, C, D], [[HOME, A], [HOME, B], [A, C], [B, D]]);
    expect(overlaps(even)).toEqual([]);
  });

  test("a cross-link's label is clear of the cards it passes and of other labels", () => {
    // Every system joined to every other.
    const all = [HOME, A, B, C];
    const pairs = all.flatMap((a, i) => all.slice(i + 1).map((b): [number, number] => [a, b]));
    expect(overlaps(mapOf([HOME], all, pairs))).toEqual([]);
    // Down two rows, past the card between.
    const past = mapOf(
      [HOME],
      [HOME, A, B, C, D, E],
      [[HOME, A], [A, B], [B, C], [HOME, D], [D, E], [D, C], [A, E]],
    );
    expect(overlaps(past)).toEqual([]);
    // Between two chains, their homes included.
    const chains = mapOf(
      [HOME, HOME2],
      [HOME, HOME2, A, B, C, D],
      [[HOME, A], [HOME, B], [HOME2, C], [HOME2, D], [HOME, HOME2], [A, D], [HOME2, B]],
    );
    expect(overlaps(chains)).toEqual([]);
  });

  test("two connections between the same systems have a label each", () => {
    const twice = mapOf([HOME], [HOME, A], [[HOME, A]]);
    twice.connections.push({ ...link(HOME, A, false), id: `${HOME}:${A}@${HOME}/ABC-123` });
    expect(overlaps(twice)).toEqual([]);
  });
});

describe("keepMeasured", () => {
  // Svelte Flow draws a line only between cards it has measured, and a
  // card laid out again is a new node: without its size it would lose its
  // lines until measured again, a flicker on every push.
  test("a card laid out again keeps the size it was measured at; a new one has none", () => {
    const before = flowGraph(view, null).nodes.map((n) =>
      n.id === String(HOME) ? { ...n, measured: { width: 168, height: 64 } } : n,
    );
    const after = keepMeasured(flowGraph(view, null).nodes, before);
    expect(after.find((n) => n.id === String(HOME))!.measured).toEqual({ width: 168, height: 64 });
    expect(after.find((n) => n.id === String(JITA))!.measured).toBeUndefined();
  });
});
