/**
 * Test maps and the changes played on them (#688, "Testing Decisions"). A map
 * holds only its shape: no names, holes or times.
 */

export interface Connection {
  id: string;
  a: number;
  b: number;
  collapsed: boolean;
  /** From EVE-Scout: an import-only system with one of these is a dead end. */
  imported: boolean;
  /** The signature it claims in system `a`, if it took an unknown system's place. */
  a_sig?: string;
}

export interface Shape {
  /** In the order of the home list. */
  homes: number[];
  pins: number[];
  /** EVE-Scout's hubs, whose dead ends fold into one card. */
  hubs: number[];
  /** The hubs whose dead ends are unfolded. */
  unfolded: number[];
  systems: number[];
  connections: Connection[];
  unknowns: { system: number; sig_id: string }[];
  /** Dead ends with a character in them, which have cards of their own (#688 D16). */
  present?: number[];
}

export type Change =
  /** A new system past `from`, in place of unknown system `unknown` if given, or by an import. */
  | { do: "add"; from: number; system: number; connection: string; unknown?: string; imported?: true }
  /** A system nothing leads to yet. A pinned one stays when it is cut off. */
  | { do: "appear"; system: number; pinned: boolean }
  /** A connection between two systems that are there, in place of `a`'s unknown system `unknown` if given. */
  | { do: "connect"; a: number; b: number; connection: string; unknown?: string }
  | { do: "scan"; system: number; sig_ids: string[] }
  | { do: "collapse"; connection: string }
  /** Removes a connection, and takes off the view what no home reaches without it but the pinned systems. In the app a
   * pin keeps its whole chain (ADR 0024): these maps only need cards that go together. */
  | { do: "cut"; connection: string }
  /** Brings back what the last cut took. */
  | { do: "undo" }
  | { do: "unfold" | "fold"; hub: number }
  /** A character enters or leaves a system. */
  | { do: "enter" | "leave"; system: number };

export interface Step {
  name: string;
  changes: Change[];
  /** The card the view follows: the home nearest to the change. */
  follow: number;
  /** After an undo, a folding or a character leaving: how many steps ago the map looked the same. */
  sameAs?: number;
  /** The member tidies up the map (#688 D46). */
  tidyUp?: true;
  /** They undo that: how many steps ago the picture is that they had before it (D52). */
  undoTidyUp?: number;
}

export interface TestMap {
  name: string;
  about: string;
  start: Shape;
  steps: Step[];
}

/** The first home of `s` with up to `most` systems nearest to it: what was known before the rest arrives at once. */
export function beginningOf(s: Shape, most: number): Shape {
  const hidden = new Set([...deadEnds(s).values()].flat());
  const near = [...hops(s, [s.homes[0]]).keys()].filter((id) => !hidden.has(id)).slice(0, most + 1);
  const known = new Set(near);
  return {
    ...s,
    homes: s.homes.filter((id) => known.has(id)), pins: [],
    systems: s.systems.filter((id) => known.has(id)),
    connections: s.connections.filter((c) => known.has(c.a) && known.has(c.b)),
    unknowns: [],
  };
}

/** Each system's neighbours, without connection `without`. */
export function neighbours(s: Shape, without?: string): Map<number, number[]> {
  const at = new Map<number, number[]>(s.systems.map((id) => [id, []]));
  for (const c of s.connections) {
    if (c.id === without) continue;
    at.get(c.a)!.push(c.b);
    at.get(c.b)!.push(c.a);
  }
  return at;
}

/** Hops from `from` to every system it reaches. */
export function hops(s: Shape, from: number[], without?: string): Map<number, number> {
  const at = neighbours(s, without);
  const seen = new Map(from.map((id) => [id, 0]));
  const queue = [...from];
  for (const id of queue) {
    for (const next of at.get(id) ?? []) {
      if (seen.has(next)) continue;
      seen.set(next, seen.get(id)! + 1);
      queue.push(next);
    }
  }
  return seen;
}

/** The systems cutting `connection` hides: what no home reaches then, but for
 * the pinned ones. */
export function cutOff(s: Shape, connection: string): Set<number> {
  const c = s.connections.find((c) => c.id === connection)!;
  const anchored = hops(s, s.homes, connection);
  if (!anchored.has(c.a) && !anchored.has(c.b)) {
    throw new Error(`no home reaches ${connection}`);
  }
  const past = hops(s, [c.a, c.b].filter((id) => !anchored.has(id)), connection);
  return new Set([...past.keys()].filter((id) => !s.pins.includes(id)));
}

type Taken = Pick<Shape, "systems" | "connections" | "unknowns">;

/** The map at the start and after each step. */
export function play(map: TestMap): Shape[] {
  const shapes = [map.start];
  let taken: Taken | null = null;
  for (const step of map.steps) {
    let s = structuredClone(shapes.at(-1)!);
    for (const c of step.changes) [s, taken] = applied(s, c, taken);
    s.systems.sort((p, q) => p - q);
    shapes.push(s);
  }
  return shapes;
}

export function applied(s: Shape, c: Change, taken: Taken | null): [Shape, Taken | null] {
  switch (c.do) {
    case "add":
      s.systems.push(c.system);
      s.connections.push({
        id: c.connection, a: c.from, b: c.system, collapsed: false, imported: c.imported ?? false,
        ...(c.unknown !== undefined && { a_sig: c.unknown }),
      });
      s.unknowns = s.unknowns.filter((u) => u.system !== c.from || u.sig_id !== c.unknown);
      return [s, taken];
    case "appear":
      s.systems.push(c.system);
      if (c.pinned) s.pins.push(c.system);
      return [s, taken];
    case "connect":
      s.connections.push({
        id: c.connection, a: c.a, b: c.b, collapsed: false, imported: false,
        ...(c.unknown !== undefined && { a_sig: c.unknown }),
      });
      s.unknowns = s.unknowns.filter((u) => u.system !== c.a || u.sig_id !== c.unknown);
      return [s, taken];
    case "scan":
      s.unknowns.push(...c.sig_ids.map((sig_id) => ({ system: c.system, sig_id })));
      return [s, taken];
    case "collapse":
      s.connections.find((x) => x.id === c.connection)!.collapsed = true;
      return [s, taken];
    case "cut": {
      const off = cutOff(s, c.connection);
      const goes = (x: Connection) => x.id === c.connection || off.has(x.a) || off.has(x.b);
      const gone = {
        systems: s.systems.filter((id) => off.has(id)),
        connections: s.connections.filter(goes),
        unknowns: s.unknowns.filter((u) => off.has(u.system)),
      };
      return [
        {
          ...s,
          systems: s.systems.filter((id) => !off.has(id)),
          connections: s.connections.filter((x) => !goes(x)),
          unknowns: s.unknowns.filter((u) => !off.has(u.system)),
        },
        gone,
      ];
    }
    case "undo":
      s.systems.push(...taken!.systems);
      s.connections.push(...taken!.connections);
      s.unknowns.push(...taken!.unknowns);
      return [s, null];
    case "unfold":
      s.unfolded.push(c.hub);
      return [s, taken];
    case "fold":
      s.unfolded = s.unfolded.filter((h) => h !== c.hub);
      return [s, taken];
    case "enter":
      s.present = [...(s.present ?? []), c.system];
      return [s, taken];
    case "leave":
      s.present = s.present?.filter((id) => id !== c.system);
      return [s, taken];
  }
}

/** Each hub's dead ends that are in its group, by the app's rule (`group_dead_ends` in `map_view.rs`). */
export function deadEnds(s: Shape): Map<number, number[]> {
  const groups = new Map<number, number[]>();
  for (const id of s.systems) {
    if (s.hubs.includes(id) || s.homes.includes(id) || s.pins.includes(id) || s.present?.includes(id)) continue;
    const at = s.connections.filter((c) => c.a === id || c.b === id);
    if (at.length !== 1 || !at[0].imported) continue;
    const hub = at[0].a === id ? at[0].b : at[0].a;
    if (s.hubs.includes(hub)) groups.set(hub, [...(groups.get(hub) ?? []), id]);
  }
  return groups;
}

/** Independent loops, not counting further connections between the same two systems. */
export function loops(s: Shape): number {
  const pairs = new Set(s.connections.map(pairOf));
  let chains = 0;
  const seen = new Set<number>();
  for (const id of s.systems) {
    if (seen.has(id)) continue;
    chains++;
    for (const x of hops(s, [id]).keys()) seen.add(x);
  }
  return pairs.size - s.systems.length + chains;
}

/** The same for all connections between the same two systems. */
export function pairOf({ a, b }: { a: number; b: number }): string {
  return a < b ? `${a}:${b}` : `${b}:${a}`;
}
