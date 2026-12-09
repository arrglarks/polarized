/**
 * PROTOTYPE (#67), throwaway: a fake Rust side for the cascade-removal
 * confirmation prototype. Everything lives in memory; reload to reset.
 *
 * The subtree follows "Decide: the boundary of a root signature's subtree"
 * (#65); removal marks follow ADR 0011 (#64).
 */
import { mockIPC } from "@tauri-apps/api/mocks";
import {
  events,
  type ConnectionLine,
  type MapView,
  type PresenceEntry,
  type SignatureGroup,
  type SignatureLine,
  type SystemCard,
} from "../../lib/bindings";

const MAP_ID = "0123456789abcdef0123456789abcdef";
const NOW = Date.now();
const MIN = 60_000;

type Sys = SystemCard & { removed: boolean };
type Conn = ConnectionLine & { removed: boolean };

/** What would go if these signatures were removed. */
export type Preview = {
  /** The removed signatures that are claimed by a connection's wormhole. */
  roots: { sig_id: string; connection: string; far: string; far_survives: boolean }[];
  /** Systems that would be hidden, nearest first. */
  systems: { id: number; name: string; class: string | null; label: string | null; signatures: number }[];
  /** Connection IDs that would be hidden, roots included. */
  connections: string[];
  /** Pinned systems left behind on their own. */
  lonely_pins: string[];
  /** Characters now inside a system that would be hidden. */
  characters: { name: string; ours: boolean; system: string }[];
  /** Other signatures in the request (not claimed): just deleted. */
  plain: string[];
};

let systems: Sys[] = [];
let connections: Conn[] = [];
let homes: number[] = [];
let selected: number | null = null;
let undoStack: { systems: Sys[]; connections: Conn[]; selected: number | null }[] = [];

function sig(sig_id: string, group: SignatureGroup, name: string | null = null, signal = 100): SignatureLine {
  return { sig_id, scan_group: "Signature", group, name, signal };
}

function sys(id: number, name: string, cls: string, extra: Partial<Sys> = {}): Sys {
  return {
    id,
    name,
    class: cls,
    region: cls.startsWith("C") ? "A-R00001" : "The Citadel",
    statics: [],
    effect: null,
    label: null,
    notes: null,
    home: false,
    pinned: false,
    signatures: [],
    offered_for_removal: [],
    removed: false,
    ...extra,
  };
}

/** A connection; `ends` is [system, sig ID] for each side, in any order. */
function conn(
  x: [number, string | null, string | null],
  y: [number, string | null, string | null],
  extra: Partial<Conn> = {},
): Conn {
  const [lo, hi] = x[0] < y[0] ? [x, y] : [y, x];
  const hole = (e: typeof x) => ({ system: e[0], sig_id: e[1], hole_type: e[2], details: null });
  return {
    id: `${lo[0]}:${hi[0]}`,
    a: lo[0],
    b: hi[0],
    collapsed: false,
    a_wormhole: hole(lo),
    b_wormhole: hole(hi),
    first_seen: NOW - 90 * MIN,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: { eol_at: NOW + 10 * 60 * MIN, expires_at: NOW + 14 * 60 * MIN },
    removed: false,
    ...extra,
  };
}

const H = 31000101, A = 31000202, B = 31000303, C = 30002053, D = 31000404,
  P = 31000505, Q = 31000606, L = 30002813, M = 31000707, N = 31000808;

export function reset() {
  homes = [H];
  selected = H;
  undoStack = [];
  systems = [
    sys(H, "J102030", "C2", {
      home: true,
      label: "Home",
      statics: [{ code: "D382", leads_to: "C2" }, { code: "N062", leads_to: "HS" }],
      signatures: [
        sig("ABC-123", "Wormhole", "U210"),
        sig("DEF-111", "Data", "Unsecured Perimeter Comms Relay"),
        sig("GHI-222", "Relic", "Forgotten Perimeter Coronation Platform"),
        sig("KLM-456", "Wormhole", "D382"),
        sig("NOP-333", "Unknown", null, 34),
        sig("QRS-321", "Wormhole", "K162"),
        sig("XYZ-789", "Wormhole", "N062"),
      ],
    }),
    sys(A, "J150401", "C5", { effect: "Wolf-Rayet", label: "Farm", signatures: [sig("AAH-001", "Wormhole", "K162"), sig("ABB-102", "Wormhole", "C247"), sig("ADD-103", "Wormhole", "H296"), sig("AGS-104", "Gas")] }),
    sys(B, "J200715", "C3", { signatures: [sig("BAA-201", "Wormhole", "K162"), sig("BCC-300", "Wormhole", "D845"), sig("BPP-400", "Wormhole", "K162")] }),
    sys(C, "Hek", "HS", { region: "Metropolis", signatures: [sig("CBB-310", "Wormhole", "K162")] }),
    sys(D, "J120412", "C4", { signatures: [] }),
    sys(P, "J130101", "C1", { pinned: true, label: "Ore site", signatures: [sig("PBB-401", "Wormhole", "E545"), sig("PQQ-500", "Wormhole", "K162"), sig("POR-501", "Ore")] }),
    sys(Q, "J133210", "C3", { signatures: [] }),
    sys(L, "Tama", "LS", { region: "The Citadel", signatures: [sig("LHH-600", "Wormhole", "K162")] }),
    sys(M, "J164710", "C2", { signatures: [sig("MHH-700", "Wormhole", "K162"), sig("MNN-901", "Wormhole", "K162")] }),
    sys(N, "J110903", "C4", { signatures: [sig("NHH-800", "Wormhole", "B274"), sig("NMM-900", "Wormhole", "D382")] }),
  ];
  connections = [
    conn([H, "ABC-123", "U210"], [A, "AAH-001", "K162"]),
    conn([A, "ABB-102", "C247"], [B, "BAA-201", "K162"]),
    conn([B, "BCC-300", "D845"], [C, "CBB-310", "K162"]),
    conn([A, "ADD-103", "H296"], [D, null, "K162"], {
      collapsed: true,
      reported: { eol: null, mass: null, collapsed: NOW - 20 * MIN },
      estimate: null,
    }),
    conn([B, "BPP-400", "K162"], [P, "PBB-401", "E545"]),
    conn([P, "PQQ-500", "K162"], [Q, null, null]),
    conn([H, "XYZ-789", "N062"], [L, "LHH-600", "K162"]),
    conn([H, "KLM-456", "D382"], [M, "MHH-700", "K162"]),
    conn([H, "QRS-321", "K162"], [N, "NHH-800", "B274"]),
    conn([N, "NMM-900", "D382"], [M, "MNN-901", "K162"]),
  ];
}

const presence: PresenceEntry[] = [
  { character_id: 1, name: "Ada Vey", ours: true, online: true, system_id: H, system_name: "J102030", ship_type_name: "Heron", ship_name: "Ada's Heron", last_heard_at: NOW, stale: false },
  { character_id: 2, name: "Rin Tanaka", ours: false, online: true, system_id: B, system_name: "J200715", ship_type_name: "Procurer", ship_name: "Dig Dug", last_heard_at: NOW, stale: false },
];

const byId = (id: number) => systems.find((s) => s.id === id)!;
const live = () => connections.filter((c) => !c.removed);

function view(): MapView {
  const shownConns = connections.filter(
    (c) => !c.removed && !byId(c.a).removed && !byId(c.b).removed,
  );
  const linked = new Set(shownConns.flatMap((c) => [c.a, c.b]));
  const shown = systems
    .filter((s) => homes.includes(s.id) || (!s.removed && (s.pinned || linked.has(s.id))))
    .map(({ removed: _, ...card }) => card)
    .sort((x, y) => x.id - y.id);
  if (selected !== null && !shown.some((s) => s.id === selected)) selected = null;
  return {
    map_id: MAP_ID,
    name: "Prototype: cascade removal",
    homes,
    systems: shown,
    connections: shownConns.map(({ removed: _, ...line }) => line),
    selected,
  };
}

function push() {
  events.activeMapView.emit({ map: view() });
}

/** The connection claiming `sigId` in `system`, if any. */
function claimedBy(system: number, sigId: string): Conn | undefined {
  return live().find(
    (c) =>
      (c.a === system && c.a_wormhole.sig_id === sigId) ||
      (c.b === system && c.b_wormhole.sig_id === sigId),
  );
}

function reach(starts: number[], over: Conn[], stop: (id: number) => boolean = () => false): Set<number> {
  const seen = new Set<number>();
  const queue = [...starts];
  while (queue.length > 0) {
    const at = queue.shift()!;
    if (seen.has(at) || stop(at)) continue;
    seen.add(at);
    for (const c of over) {
      if (c.a === at) queue.push(c.b);
      else if (c.b === at) queue.push(c.a);
    }
  }
  return seen;
}

/** #65's boundary for one root connection `r`, removed from `system`. */
function subtreeOf(r: Conn, system: number): { systems: number[]; connections: string[]; farSurvives: boolean } {
  const others = live().filter((c) => c.id !== r.id);
  const open = (cs: Conn[]) => cs.filter((c) => !c.collapsed);
  const anchors = [...homes];
  const withR = reach([r.a], open(live()));
  if (!homes.some((h) => withR.has(h))) anchors.push(system);
  const survivors = reach(anchors, open(others));
  const pinned = new Set(systems.filter((s) => s.pinned).map((s) => s.id));
  const walk = reach([r.a, r.b], others, (id) => survivors.has(id));
  const gone = [...walk].filter((id) => !pinned.has(id));
  const goneSet = new Set(gone);
  const conns = [r.id, ...others.filter((c) => goneSet.has(c.a) || goneSet.has(c.b)).map((c) => c.id)];
  const far = r.a === system ? r.b : r.a;
  return { systems: gone, connections: conns, farSurvives: !goneSet.has(far) };
}

export function preview(system: number, sigIds: string[]): Preview {
  const roots: Preview["roots"] = [];
  const gone = new Set<number>();
  const goneConns = new Set<string>();
  const plain: string[] = [];
  for (const id of sigIds) {
    const r = claimedBy(system, id);
    if (!r) {
      plain.push(id);
      continue;
    }
    const sub = subtreeOf(r, system);
    const far = r.a === system ? r.b : r.a;
    roots.push({ sig_id: id, connection: r.id, far: byId(far).name, far_survives: sub.farSurvives });
    sub.systems.forEach((s) => gone.add(s));
    sub.connections.forEach((c) => goneConns.add(c));
  }
  // Nearest first: the order the walk found them is good enough for a sketch.
  const goneSystems = [...gone].map(byId);
  const lonely = systems
    .filter((s) => s.pinned && !s.removed && !gone.has(s.id))
    .filter((s) => {
      const left = live().filter((c) => !goneConns.has(c.id) && (c.a === s.id || c.b === s.id));
      const had = live().some((c) => goneConns.has(c.id) && (c.a === s.id || c.b === s.id));
      return had && left.length === 0;
    })
    .map((s) => s.name);
  return {
    roots,
    systems: goneSystems.map((s) => ({ id: s.id, name: s.name, class: s.class, label: s.label, signatures: s.signatures.length })),
    connections: [...goneConns],
    lonely_pins: lonely,
    characters: presence
      .filter((p) => p.system_id !== null && gone.has(p.system_id))
      .map((p) => ({ name: p.name, ours: p.ours, system: byId(p.system_id!).name })),
    plain,
  };
}

function snapshot() {
  undoStack.push({
    systems: structuredClone(systems),
    connections: structuredClone(connections),
    selected,
  });
}

function removeSignatures(system: number, sigIds: string[]) {
  snapshot();
  const p = preview(system, sigIds);
  const s = byId(system);
  s.signatures = s.signatures.filter((x) => !sigIds.includes(x.sig_id));
  s.offered_for_removal = [];
  const gone = new Set(p.systems.map((x) => x.id));
  systems.forEach((x) => gone.has(x.id) && (x.removed = true));
  connections.forEach((c) => p.connections.includes(c.id) && (c.removed = true));
  push();
  return p;
}

function paste(system: number) {
  // The scan has everything but one wormhole with a subtree, one closed by
  // a loop (empty subtree), and a data site that despawned.
  const s = byId(system);
  const missing = ["ABC-123", "DEF-111", "KLM-456"].filter((id) =>
    s.signatures.some((x) => x.sig_id === id),
  );
  s.offered_for_removal = missing;
  push();
  events.notice.emit({
    kind: "PasteAccepted",
    map_id: MAP_ID,
    system_id: system,
    system_name: s.name,
    added: 0,
    updated: s.signatures.length - missing.length,
    missing,
  });
}

export function install() {
  reset();
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "get_installation":
          return { active_map: MAP_ID, eol_threshold_minutes: 240, tor: { kind: "Ready" } };
        case "get_maps":
          return {
            maps: [
              { map_id: MAP_ID, name: "Prototype: cascade removal", active: true, arrived: true, reachable_peers: 1, known_peers: 1, last_synced_at: NOW, refusal: null },
            ],
          };
        case "get_active_map_view":
          return { map: view() };
        case "get_characters":
          return { characters: [] };
        case "get_presence":
          return { map_id: MAP_ID, characters: presence };
        case "get_active_map_peers":
          return { map_id: MAP_ID, peers: [] };
        case "select_system":
          selected = a.systemId;
          push();
          return null;
        case "remove_signatures":
          removeSignatures(a.systemId, a.sigIds);
          return null;
        case "paste_scan":
          if (a.systemId ?? selected) paste(a.systemId ?? selected);
          return null;
        case "prototype_preview":
          return preview(a.systemId, a.sigIds);
        case "prototype_paste":
          paste(selected ?? H);
          return null;
        case "prototype_undo": {
          const last = undoStack.pop();
          if (last) {
            systems = last.systems;
            connections = last.connections;
            selected = last.selected;
            push();
          }
          return null;
        }
        case "prototype_reset":
          reset();
          push();
          return null;
        default:
          console.info("[prototype] ignored command", cmd, a);
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
