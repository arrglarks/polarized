// PROTOTYPE (throwaway): a fake but realistic map, generated from a seed so every
// variant shows the same chain. Not the real domain model.
import dagre from '@dagrejs/dagre';

function rng(seed) {
  return () => {
    seed = (seed * 1664525 + 1013904223) % 4294967296;
    return seed / 4294967296;
  };
}

export const CLASS_COLOURS = {
  HS: '#2ea043', LS: '#d9822b', NS: '#da3633',
  C1: '#56d4f5', C2: '#2fa8f0', C3: '#2f7cf0', C4: '#5a5ff0', C5: '#8b5cf6', C6: '#c04cf0',
  Thera: '#e3b341', C13: '#8b949e', Pochven: '#a0213a',
};

export const MASS_COLOURS = { stable: '#8b949e', reduced: '#e3a008', critical: '#f85149' };
export const COLLAPSED_COLOUR = '#6e7681';

const KSPACE = {
  HS: ['Amarr', 'Hek', 'Rens', 'Dodixie', 'Otela', 'Uitra', 'Hophib', 'Penirgman', 'Sobaseki', 'Akora'],
  LS: ['Tama', 'Amamake', 'Old Man Star', 'Huola', 'Rancer', 'Aldrat', 'Egghelende', 'Kedama'],
  NS: ['1DQ1-A', 'HED-GP', 'EC-P8R', 'NOL-M9', 'M-OEE8', '9-VO0Q', 'Y-2ANO', 'PR-8CA'],
};
const EFFECTS = ['Pulsar', 'Wolf-Rayet', 'Black Hole', 'Cataclysmic', 'Magnetar', 'Red Giant'];
const WH_CLASSES = ['C1', 'C2', 'C3', 'C3', 'C4', 'C5', 'C5', 'C6'];
const HOLE_TYPES = ['H296', 'V753', 'N062', 'B274', 'D845', 'U210', 'C247', 'X877', 'Z142', 'E175'];

/** Generates `n` systems branching out from a C2 home, plus one pinned system off the chain. */
export function makeMap(n = 25, seed = 7) {
  const r = rng(seed);
  const pick = (a) => a[Math.floor(r() * a.length)];
  const used = new Set();
  const systems = [];
  const connections = [];

  const mkSystem = (cls, extra = {}) => {
    let name;
    if (KSPACE[cls]) {
      name = pick(KSPACE[cls]);
      if (used.has(name)) name = `${name} ${systems.length}`;
    } else if (cls === 'Thera') name = 'Thera';
    else name = `J${100000 + Math.floor(r() * 99999)}`;
    used.add(name);
    const s = {
      id: `s${systems.length}`,
      name,
      cls,
      sigs: Math.floor(r() * 14),
      unscanned: 0,
      effect: !KSPACE[cls] && r() < 0.3 ? pick(EFFECTS) : null,
      home: false,
      pinned: false,
      chars: r() < 0.15 ? 1 + Math.floor(r() * 3) : 0,
      ...extra,
    };
    s.unscanned = Math.floor(r() * (s.sigs + 1));
    systems.push(s);
    return s;
  };

  const home = mkSystem('C2', { home: true, sigs: 6, unscanned: 0, chars: 4, name: 'J105443', effect: null });

  const connect = (a, b) => {
    const collapsed = r() < 0.12;
    const m = r();
    connections.push({
      id: [a.id, b.id].sort().join('~'),
      source: a.id,
      target: b.id,
      hole: pick(HOLE_TYPES),
      eol: r() < 0.25,
      mass: m < 0.6 ? 'stable' : m < 0.88 ? 'reduced' : 'critical',
      frigate: r() < 0.08,
      collapsed,
    });
  };

  // Home's two statics: a C3 and high-sec.
  const frontier = [];
  for (const cls of ['C3', 'HS']) {
    const s = mkSystem(cls);
    connect(home, s);
    frontier.push([s, 1]);
  }
  // Wandering holes into home.
  const w = mkSystem(pick(WH_CLASSES));
  connect(home, w);
  frontier.push([w, 1]);

  while (systems.length < n && frontier.length) {
    // Breadth-ish growth with some randomness so branches have different depths.
    const idx = Math.floor(r() * Math.min(frontier.length, 4));
    const [parent, depth] = frontier.splice(idx, 1)[0];
    const kids = depth > 6 ? 0 : 1 + Math.floor(r() * 3);
    for (let i = 0; i < kids && systems.length < n; i++) {
      const roll = r();
      const cls = roll < 0.55 ? pick(WH_CLASSES) : roll < 0.75 ? 'HS' : roll < 0.88 ? 'LS' : roll < 0.97 ? 'NS' : 'Thera';
      const s = mkSystem(cls === 'Thera' && used.has('Thera') ? 'C13' : cls);
      connect(parent, s);
      frontier.push([s, depth + 1]);
    }
    if (!frontier.length && systems.length < n) frontier.push([pick(systems), 1]);
  }

  // A pinned system off the chain (a map can hold disconnected systems).
  mkSystem('C5', { pinned: true, name: 'J164710', effect: 'Wolf-Rayet' });
  return { systems, connections };
}

/** Tree layout from home, left to right. Same function for both libraries so layout isn't what's compared. */
export function layout(systems, connections, { w, h, rankdir = 'LR', nodesep = 12, ranksep = 40 }) {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir, nodesep, ranksep, marginx: 20, marginy: 20 });
  g.setDefaultEdgeLabel(() => ({}));
  for (const s of systems) g.setNode(s.id, { width: w, height: h });
  for (const c of connections) g.setEdge(c.source, c.target);
  dagre.layout(g);
  const pos = {};
  for (const s of systems) {
    const n = g.node(s.id);
    pos[s.id] = { x: n.x - w / 2, y: n.y - h / 2 };
  }
  return pos;
}

/** Live churn: mutate a random connection's state and a random system's sig count. */
export function churn(map, r = Math.random) {
  const c = map.connections[Math.floor(r() * map.connections.length)];
  const roll = r();
  if (roll < 0.33) c.eol = !c.eol;
  else if (roll < 0.66) c.mass = c.mass === 'stable' ? 'reduced' : c.mass === 'reduced' ? 'critical' : 'stable';
  else c.collapsed = !c.collapsed;
  const s = map.systems[Math.floor(r() * map.systems.length)];
  s.sigs = Math.max(0, s.sigs + (r() < 0.5 ? -1 : 1));
  s.unscanned = Math.min(s.unscanned, s.sigs);
  return { connection: c, system: s };
}
