/** Makes test maps and their steps from a seed: the same seed, the same map. */
import {
  applied, cutOff, deadEnds, hops, loops, neighbours, pairKey,
  type Change, type Shape, type Step, type TestMap,
} from "./model";

export interface Recipe {
  name: string;
  about: string;
  seed: number;
  /** Systems in all, dead ends included. */
  systems: number;
  /** Homes per chain: `[2, 1]` is two linked homes and a home of its own. */
  chains: number[];
  loops: number;
  /** Connections of the best-connected system that isn't a home, if set. */
  busiest?: number;
  /** Dead ends of an EVE-Scout hub, folded at the start. */
  deadEnds?: number;
  /** Further connections between two systems already connected. */
  parallels?: number;
  collapsed?: number;
  unknowns?: number;
  /** Pinned systems with no connection. */
  pins?: number;
  /** Has chains without a home that get connected. */
  joins?: boolean;
  /** Ends with a sync that brings more systems than the map has. */
  largeSync?: boolean;
}

type Random = () => number;

/** Numbers from 0 up to 1 (mulberry32). */
function random(seed: number): Random {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

function pick<T>(r: Random, from: readonly T[], weight: (x: T) => number = () => 1): T {
  const weights = from.map(weight);
  let left = r() * weights.reduce((a, b) => a + b, 0);
  if (from.length === 0) throw new Error("nothing to pick from");
  for (let i = 0; i < from.length; i++) if ((left -= weights[i]) < 0) return from[i];
  return from[from.length - 1];
}

/** Names nothing has yet. System IDs are in random order: the tree sorts by them. */
class Names {
  #ids: number[];
  #connection = 0;
  #sig = 0;
  constructor(r: Random) {
    this.#ids = Array.from({ length: 899 }, (_, i) => [r(), i + 101]).sort((p, q) => p[0] - q[0]).map(([, id]) => id);
  }
  system = () => this.#ids.pop()!;
  connection = () => `c${++this.#connection}`;
  sig = () => `u${++this.#sig}`;
}

export function generate(recipe: Recipe): TestMap {
  const r = random(recipe.seed);
  const names = new Names(r);
  const s: Shape = { homes: [], pins: [], hubs: [], unfolded: [], systems: [], connections: [], unknowns: [] };
  const link = (a: number, b: number, imported = false) =>
    s.connections.push({ id: names.connection(), a, b, collapsed: false, imported });
  const grow = (from: number, imported = false): number => {
    const id = names.system();
    s.systems.push(id);
    link(from, id, imported);
    return id;
  };

  // Homes first, each chain's joined by a system in between.
  const chainOf = new Map<number, number>();
  recipe.chains.forEach((homes, chain) => {
    for (let i = 0; i < homes; i++) {
      const home = names.system();
      s.systems.push(home);
      s.homes.push(home);
      chainOf.set(home, chain);
      if (i > 0) {
        const between = grow(s.homes.at(-2)!);
        chainOf.set(between, chain);
        link(between, home);
      }
    }
  });
  const degree = (id: number) => s.connections.filter((c) => c.a === id || c.b === id).length;
  let busiest: number | null = null;
  if (recipe.busiest !== undefined) {
    busiest = grow(s.homes[0]);
    chainOf.set(busiest, 0);
    while (degree(busiest) < recipe.busiest) chainOf.set(grow(busiest), 0);
  }
  if (recipe.deadEnds !== undefined) {
    const scout = grow(pick(r, s.systems.filter((id) => id !== busiest && !s.homes.includes(id))));
    chainOf.set(scout, 0);
    s.hubs.push(scout);
    for (let i = 0; i < recipe.deadEnds; i++) grow(scout, true);
  }
  // Then systems one by one: homes and the last ones found get more of them.
  while (s.systems.length < recipe.systems - (recipe.pins ?? 0)) {
    const depth = hops(s, s.homes);
    const from = pick(r, [...chainOf.keys()], (id) =>
      id === busiest || s.hubs.includes(id) || depth.get(id)! > 7 ? 0
      : s.homes.includes(id) ? 3 : [2, 2, 2, 1, 0.4, 0.1][degree(id)] ?? 0.02);
    chainOf.set(grow(from), chainOf.get(from)!);
  }
  const bare = new Set([...deadEnds(s).values()].flat());
  while (loops(s) < recipe.loops) {
    const [a, b] = loopEnds(r, s, bare, 2, 6);
    link(a, b);
  }
  for (let i = 0; i < (recipe.parallels ?? 0); i++) {
    const c = pick(r, s.connections.filter((c) => !c.imported));
    link(c.a, c.b);
  }
  for (let i = 0; i < (recipe.collapsed ?? 0); i++) {
    pick(r, s.connections.filter((c) => !c.imported && !c.collapsed)).collapsed = true;
  }
  for (let i = 0; i < (recipe.unknowns ?? 0); i++) {
    s.unknowns.push({ system: pick(r, [...chainOf.keys()]), sig_id: names.sig() });
  }
  for (let i = 0; i < (recipe.pins ?? 0); i++) {
    const pin = names.system();
    s.systems.push(pin);
    s.pins.push(pin);
  }
  s.systems.sort((p, q) => p - q);
  return { name: recipe.name, about: recipe.about, start: s, steps: steps(r, names, s, recipe) };
}

/** Two systems not connected yet, `least` to `most` hops apart, or else as near to `least` as there are. */
function loopEnds(r: Random, s: Shape, not: ReadonlySet<number>, least: number, most: number): [number, number] {
  const some = [...hops(s, s.homes).keys()].filter((id) => !not.has(id));
  const pairs = some.flatMap((a) =>
    [...hops(s, [a])].filter(([b, d]) => a < b && !not.has(b) && d >= 2 && d <= most).map(([b, d]) => ({ a, b, d })));
  const furthest = Math.max(...pairs.map((p) => p.d));
  const { a, b } = pick(r, pairs.filter((p) => p.d >= Math.min(least, furthest)));
  return [a, b];
}

/** The changes each map goes through, one step after another. */
function steps(r: Random, names: Names, start: Shape, recipe: Recipe): Step[] {
  const out: Step[] = [];
  let s = structuredClone(start);
  let taken: Parameters<typeof applied>[2] = null;
  const step = (name: string, at: number, changes: Change[], sameAs?: number) => {
    const depth = hops(s, [at]);
    const near = s.homes.filter((h) => depth.has(h)).sort((p, q) => depth.get(p)! - depth.get(q)!);
    for (const c of changes) [s, taken] = applied(structuredClone(s), c, taken);
    out.push({ name, follow: near[0] ?? s.homes[0], changes, ...(sameAs && { sameAs }) });
  };
  const folded = () => new Set([...deadEnds(s).values()].flat());
  // What members edit: systems a home reaches, but no folded dead ends or hubs.
  const open = () => {
    const not = folded();
    return [...hops(s, s.homes).keys()].filter((id) => !not.has(id) && !s.hubs.includes(id));
  };
  const add = (from: number): Change => ({ do: "add", from, system: names.system(), connection: names.connection() });
  /** Connections whose cut takes `least` to `most` systems, or the nearest to that. */
  const cuttable = (least: number, most: number) => {
    const reached = hops(s, s.homes);
    const all = s.connections
      .filter((c) => !c.imported && reached.has(c.a))
      .map((c) => ({ c, n: cutOff(s, c.id).size }));
    // In a small map with many loops, every cut may leave a way round.
    const some = all.filter((x) => x.n > 0);
    const sizes = some.length > 0 ? some : all;
    const fits = sizes.filter((x) => x.n >= least && x.n <= most);
    return (fits.length > 0 ? fits : sizes.sort((p, q) => Math.abs(p.n - least) - Math.abs(q.n - least)).slice(0, 1)).map((x) => x.c);
  };

  /**
   * Chains without a home and pinned systems that get connected (#688 D11).
   * They have their own random numbers, so that the steps before stay the same.
   */
  const joins = () => {
    const q = random(recipe.seed + 500_000);
    let made = 0;
    const loose = (count: number, unknowns = 0, pinned = false): { systems: number[]; changes: Change[] } => {
      const systems = [names.system()];
      const changes: Change[] = [{ do: "appear", system: systems[0], pinned }];
      while (systems.length < count) {
        const system = names.system();
        changes.push({ do: "add", from: pick(q, systems), system, connection: names.connection() });
        systems.push(system);
      }
      if (count > 4) changes.push({ do: "connect", a: systems[1], b: systems[count - 1], connection: names.connection() });
      for (let i = 0; i < unknowns; i++) changes.push({ do: "scan", system: pick(q, systems), sig_ids: [`w${++made}`] });
      return { systems, changes };
    };
    const connect = (a: number, b: number, unknown?: string): Change =>
      ({ do: "connect", a, b, connection: names.connection(), ...(unknown !== undefined && { unknown }) });
    const some = () => pick(q, open());

    const size = Math.max(3, Math.min(15, Math.round(s.systems.length * 0.15)));
    const [large, one, other, late] = [loose(size, 2), loose(3), loose(3), loose(4, 1)];
    const [pin, second] = [loose(1, 0, true), loose(1, 0, true)];
    const seen = some();
    step("Chains without a home appear", seen, [
      ...[large, one, other, pin, second, late].flatMap((c) => c.changes),
      { do: "scan", system: seen, sig_ids: ["w0"] },
    ]);
    step("Two chains without a home are joined", one.systems[0], [connect(pick(q, one.systems), pick(q, other.systems))]);
    let at = some();
    step("A chain without a home is joined to one with a home", at, [connect(at, pick(q, large.systems))]);
    step("An unknown system turns out to be in a chain without a home", seen, [connect(seen, pick(q, one.systems), "w0")]);

    at = some();
    const between = add(at) as Extract<Change, { do: "add" }>;
    step("Several chains without a home are joined at once", at, [
      connect(pick(q, late.systems), pin.systems[0]),
      connect(pick(q, late.systems), some()),
      between,
      connect(between.system, second.systems[0]),
    ]);
    step("What leads to a pinned system is cut off", at, [{ do: "cut", connection: between.connection }]);
    step("That is undone", at, [{ do: "undo" }], 2);
  };

  const from = pick(r, open());
  step("A system is added", from, [add(from)]);

  const ghosts = s.unknowns.filter((u) => open().includes(u.system));
  if (ghosts.length > 0) {
    const u = pick(r, ghosts);
    const system = names.system();
    step("An unknown system becomes known, with two new unknown systems past it", u.system, [
      { do: "add", from: u.system, system, connection: names.connection(), unknown: u.sig_id },
      { do: "scan", system, sig_ids: [names.sig(), names.sig()] },
    ]);
  }
  const loop = (name: string, least: number, most: number) => {
    const [a, b] = loopEnds(r, s, new Set([...folded(), ...s.hubs]), least, most);
    step(name, a, [{ do: "connect", a, b, connection: names.connection() }]);
  };
  loop("A short loop is closed", 2, 3);
  loop("A long loop is closed", 5, 99);

  const first = hops(s, [s.homes[0]]);
  const apart = s.homes.find((h) => !first.has(h));
  if (apart !== undefined) {
    const there = hops(s, [apart]);
    const a = pick(r, open().filter((id) => first.has(id)));
    const b = pick(r, open().filter((id) => there.has(id)));
    step("Two chains are joined", a, [{ do: "connect", a, b, connection: names.connection() }]);
  }
  const pairs = new Map<string, number>();
  for (const c of s.connections) pairs.set(pairKey(c.a, c.b), (pairs.get(pairKey(c.a, c.b)) ?? 0) + 1);
  const single = pick(r, s.connections.filter((c) => !c.imported && open().includes(c.a) && pairs.get(pairKey(c.a, c.b)) === 1));
  step("Two systems get a second connection", single.a, [
    { do: "connect", a: single.a, b: single.b, connection: names.connection() },
  ]);
  const dying = pick(r, s.connections.filter((c) => !c.imported && !c.collapsed && open().includes(c.a)));
  step("A connection collapses", dying.a, [{ do: "collapse", connection: dying.id }]);

  const size = s.systems.length;
  const cut = pick(r, cuttable(Math.max(2, size * 0.1), size * 0.3));
  step("A chain is cut off", cut.a, [{ do: "cut", connection: cut.id }]);
  step("The cut is undone", cut.a, [{ do: "undo" }], 2);

  const small = pick(r, cuttable(1, 3));
  const lost = cutOff(s, small.id);
  const left = open().filter((id) => !lost.has(id));
  const at = neighbours(s);
  const past = add(pick(r, left));
  const [p, far] = pick(r, left.flatMap((a) => left.filter((b) => a !== b && !at.get(a)!.includes(b)).map((b) => [a, b])));
  const t = pick(r, left);
  const goes = (c: { a: number; b: number }) => lost.has(c.a) || lost.has(c.b);
  const old = pick(r, s.connections.filter((c) => !c.imported && !c.collapsed && !goes(c) && c.id !== small.id));
  step("Several changes at once after a sync", p, [
    add(p),
    past,
    add((past as { system: number }).system),
    { do: "connect", a: p, b: far, connection: names.connection() },
    { do: "scan", system: t, sig_ids: [names.sig()] },
    { do: "collapse", connection: old.id },
    { do: "cut", connection: small.id },
  ]);

  const groups = [...deadEnds(s)].sort((x, y) => y[1].length - x[1].length);
  if (groups.length > 0) {
    const hub = groups[0][0];
    step("A hub's dead ends are unfolded", hub, [{ do: "unfold", hub }]);
    step("They are folded again", hub, [{ do: "fold", hub }], 2);
  }
  if (recipe.joins) joins();
  if (recipe.largeSync) {
    const known = open();
    const all = [...known];
    const changes: Change[] = [];
    // Most of it hangs on a few systems, as when a member has scanned on.
    const roots = Array.from({ length: 4 }, () => pick(r, known));
    const found = [...roots];
    while (changes.length < s.systems.length + 5) {
      const change = add(pick(r, found)) as Extract<Change, { do: "add" }>;
      changes.push(change);
      found.push(change.system);
      all.push(change.system);
    }
    for (let i = 0; i < 3; i++) {
      const a = pick(r, found.slice(roots.length));
      const b = pick(r, all.filter((id) => id !== a));
      changes.push({ do: "connect", a, b, connection: names.connection() });
    }
    step("A large sync brings more than there was", roots[0], changes);
  }
  return out;
}
