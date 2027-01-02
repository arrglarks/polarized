// PROTOTYPE, throwaway: made-up maps, and answers to what the map view asks Rust.
import {
  events,
  type ConnectionLine,
  type DeadEnds,
  type EstimateTimes,
  type MapView,
  type MassState,
  type Presence,
  type PresenceEntry,
  type SignatureLine,
  type Size,
  type SystemCard,
  type UnknownSystem,
  type WormholeLine,
} from "../lib/bindings";
import loops from "../lib/testMaps/100-eight-loops";
import real from "../lib/testMaps/63-real";

const H = 3_600_000;
const now = Date.now();
/** An estimate with `h` hours left. */
const left = (h: number): EstimateTimes => ({
  eol4h_at: now + (h - 4) * H,
  eol1h_at: now + (h - 1) * H,
  expires_at: now + h * H,
});

interface Hole {
  size?: Size;
  hours?: number;
  mass?: MassState;
  imported?: boolean;
}

function card(id: number, name: string, cls: string | null, extra: Partial<SystemCard> = {}): SystemCard {
  return {
    id, name, class: cls, region: null, statics: [], effect: null, label: null, notes: null, home: false,
    pinned: false, hub: false, import_only: false, signatures: [], offered_for_removal: null, ...extra,
  };
}

function end(system: number, sig_id: string | null, cls: string | null): WormholeLine {
  return {
    system, sig_id, hole_type: null, inferred_hole_type: null, possible_hole_types: null, class: cls,
    no_type_fits: false, overridden_class: null, details: null, claimable: [], conflict: false,
  };
}

const mass = (m?: MassState) => (m ? { mass: m, at: now } : null);

function unknown(system: number, sig_id: string, hole_type: string | null, cls: string | null, hole: Hole = {}): UnknownSystem {
  return {
    system, sig_id, hole_type, inferred_hole_type: null, class: cls, class_inferred: false, class_given: cls !== null,
    first_seen: now, expires_at: now + 20 * H, reported: { eol: null, mass: mass(hole.mass) },
    estimate: hole.hours ? left(hole.hours) : null, size: hole.size ?? null, size_inferred: false, size_given: true,
    possible_hole_types: null, no_type_fits: false, overridden_class: null, overridden_size: null, warning: false,
  };
}

function signature(sig_id: string, unclaimed: boolean): SignatureLine {
  return {
    sig_id, scan_group: "Signature", group: "Wormhole", name: null, far_end: null, unknown: unclaimed,
    can_lead_to: true, expires_at: unclaimed ? now + 20 * H : null, eol_reported: null,
  } as SignatureLine;
}

/** [from, its sig, to, its sig, what is known of the hole] */
type Link = [number, string | null, number, string | null, Hole?];

function link([from, sig, to, back, hole = {}]: Link, id: string, systems: SystemCard[]): ConnectionLine {
  const cls = (s: number) => systems.find((c) => c.id === s)?.class ?? null;
  const [p, q] = [end(from, sig, cls(to)), end(to, back, cls(from))];
  const [a, b] = from < to ? [p, q] : [q, p];
  return {
    id, a: a.system, b: b.system, collapsed: false, a_wormhole: a, b_wormhole: b, first_seen: now,
    reported: { eol: null, mass: mass(hole.mass), collapsed: null }, estimate: hole.hours ? left(hole.hours) : null,
    size: hole.size ?? null, size_inferred: false, size_given: true, overridden_size: null, warning: false,
    eve_scout_entry: hole.imported ? id : null,
  };
}

/** The view, with each system's signatures filled in from its holes. */
function view(name: string, homes: number[], systems: SystemCard[], links: Link[], unknowns: UnknownSystem[], dead_ends: DeadEnds[] = []): MapView {
  return withSignatures({
    map_id: name, name, homes, may_edit_homes: true,
    systems: systems.sort((p, q) => p.id - q.id),
    connections: links.map((l, i) => link(l, `c${i}`, systems)),
    unknowns, has_hidden_chains: false, selected: null, picks: 0, followed: null, prompts: [],
    classes: ["HS", "LS", "NS", "C1", "C2", "C3", "C4", "C5", "C6"], sizes: ["S", "M", "L", "XL"],
    dead_ends, kept_chains: [], eve_scout_import: { on: true, changed_at: null }, remove_expired: { on: false, changed_at: null },
  });
}

function withSignatures(v: MapView): MapView {
  const sigs = new Map<number, SignatureLine[]>();
  const add = (system: number, sig: string | null, unclaimed: boolean) => {
    if (sig !== null) sigs.set(system, [...(sigs.get(system) ?? []), signature(sig, unclaimed)]);
  };
  for (const c of v.connections) for (const w of [c.a_wormhole, c.b_wormhole]) add(w.system, w.sig_id, false);
  for (const u of v.unknowns) add(u.system, u.sig_id, true);
  return { ...v, systems: v.systems.map((s) => ({ ...s, signatures: sigs.get(s.id) ?? [] })) };
}

// ---- A small chain with one of each case -------------------------------------
const C = { home: 31001200, c5: 31002011, c2: 31000455, frig: 31002400, c1: 31000120, c5b: 31001999, c3: 31000900,
  amamake: 30002537, hek: 30002053, jita: 30000142, oms: 30002539, thera: 31000005, null: 30004759 };
const small = view(
  "small",
  [C.home],
  [
    card(C.home, "J114337", "C4", { home: true, label: "Home", effect: "Magnetar", statics: [{ code: "N766", class: "C2" }, { code: "C247", class: "C3" }] }),
    card(C.c5, "J160941", "C5", { statics: [{ code: "H296", class: "C5" }], effect: "Wolf-Rayet" }),
    card(C.c2, "J105258", "C2", { statics: [{ code: "A239", class: "LS" }, { code: "D845", class: "HS" }] }),
    card(C.frig, "J001229", "C13", { statics: [{ code: "M001", class: "C4" }] }),
    card(C.c1, "J172845", "C1", { statics: [{ code: "N110", class: "HS" }], pinned: true }),
    card(C.c5b, "J134512", "C5", { label: "Krabs, don't roll", effect: "Cataclysmic Variable", statics: [{ code: "H296", class: "C5" }] }),
    card(C.c3, "J212103", "C3", { statics: [{ code: "U210", class: "LS" }] }),
    card(C.amamake, "Amamake", "LS", { region: "Heimatar" }),
    card(C.hek, "Hek", "HS", { region: "Metropolis" }),
    card(C.jita, "Jita", "HS", { region: "The Forge", label: "Market" }),
    card(C.oms, "Old Man Star", "LS", { region: "Essence" }),
    card(C.thera, "Thera", "Thera", { region: "G-R00031", hub: true }),
    card(C.null, "1DQ1-A", "NS", { region: "Delve" }),
  ],
  [
    [C.home, "QKD-418", C.c5, "ZTA-905", { size: "XL", hours: 3.2 }],
    [C.home, "RMV-277", C.c2, "HBE-640", { size: "L", mass: "Reduced" }],
    // Starts like the one before.
    [C.home, "RMV-951", C.frig, "OWC-112", { size: "S" }],
    // Two ways into one system.
    [C.c2, "DUN-331", C.c1, "JSL-086", { size: "M" }],
    [C.c2, "VEX-018", C.c1, null, { size: "M", hours: 0.7, mass: "Critical" }],
    // Nobody has said which signature it is.
    [C.c2, null, C.hek, "TYF-733", { size: "L" }],
    [C.c2, "GPN-560", C.amamake, null, {}],
    [C.c5, "PLO-662", C.c5b, "EIK-349", { size: "XL", hours: 3.9, mass: "Reduced" }],
    [C.c5, "NFW-124", C.c3, "BXU-875", { size: "L" }],
    // Closes a loop.
    [C.c1, "LOP-246", C.c5b, "MNB-808", { size: "M" }],
    [C.c3, "SAH-503", C.oms, "CGR-291", { size: "L" }],
    [C.c5b, "WYD-387", C.thera, "UJE-014", { size: "XL" }],
    [C.thera, "IVT-666", C.jita, "FKM-152", { size: "L", imported: true }],
    [C.thera, "AOZ-739", C.null, "PBS-428", { size: "XL", hours: 2.4, imported: true }],
  ],
  [
    unknown(C.home, "XNC-584", "N766", "C2", { size: "L" }),
    unknown(C.c5, "KEG-207", "K162", null),
    unknown(C.c3, "TQH-990", null, null, { hours: 3.5 }),
  ],
);

// ---- The layout's test maps, with names and signatures made up -----------------
type Shape = typeof real.start;
const KSPACE = [
  ["Amarr", "HS", "Domain"], ["Dodixie", "HS", "Sinq Laison"], ["Rens", "HS", "Heimatar"], ["Tama", "LS", "The Citadel"],
  ["Uedama", "HS", "The Citadel"], ["Ahbazon", "LS", "Genesis"], ["Rancer", "LS", "Sinq Laison"], ["Kourmonen", "LS", "The Bleak Lands"],
  ["EC-P8R", "NS", "Pure Blind"], ["Oursulaert", "HS", "Essence"], ["M-OEE8", "NS", "Tribute"], ["Siseide", "LS", "Metropolis"],
  ["Niarja", "Pochven", "Pochven"], ["HED-GP", "NS", "Catch"], ["Perimeter", "HS", "The Forge"], ["Hakonen", "LS", "Lonetrek"],
] as const;
const EFFECTS = ["Pulsar", "Black Hole", "Red Giant", null, null, null];

function made(name: string, shape: Shape): MapView {
  let seed = 805;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const one = <T>(of: readonly T[]) => of[Math.floor(random() * of.length)];
  const letter = () => one([..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"]);
  const sig = () => `${letter()}${letter()}${letter()}-${100 + Math.floor(random() * 900)}`;
  const known = (chance: number) => (random() < chance ? sig() : null);
  const importedOnly = (id: number) => {
    const at = shape.connections.filter((c) => c.a === id || c.b === id);
    return at.length > 0 && at.every((c) => c.imported) && !shape.homes.includes(id) && !shape.pins.includes(id) && !shape.hubs.includes(id);
  };
  const isEnd = (id: number) =>
    importedOnly(id) && shape.connections.filter((c) => c.a === id || c.b === id).length === 1 && !shape.unknowns.some((u) => u.system === id);
  const systems = shape.systems.map((id) => {
    const extra = { home: shape.homes.includes(id), pinned: shape.pins.includes(id), hub: shape.hubs.includes(id), import_only: importedOnly(id) };
    if (extra.hub) return card(id, id === shape.hubs[0] ? "Thera" : "Turnur", id === shape.hubs[0] ? "Thera" : "LS", extra);
    if (importedOnly(id) || random() < 0.2) {
      const [n, cls, region] = one(KSPACE);
      return card(id, n, cls, { region, ...extra });
    }
    const statics = Array.from({ length: random() < 0.4 ? 2 : 1 }, (_, i) => ({ code: ["H296", "D845"][i], class: one(["C1", "C2", "C3", "C4", "C5", "HS", "LS"]) }));
    return card(id, `J${100000 + Math.floor(random() * 140000)}`, `C${1 + Math.floor(random() * 6)}`, { statics, effect: one(EFFECTS), ...extra });
  });
  const links = shape.connections.map(({ a, b, imported }): Link => [
    a, imported ? sig() : known(0.9), b, imported ? sig() : known(0.7),
    { size: one(["S", "M", "L", "L", "XL"] as const), hours: random() < 0.25 ? random() * 4 : undefined, mass: one([undefined, undefined, undefined, undefined, "Reduced", "Critical"] as const), imported },
  ]);
  const unknowns = shape.unknowns.map((u) => unknown(u.system, sig(), one([null, "K162"]), null));
  const dead_ends = shape.hubs.flatMap((hub): DeadEnds[] => {
    const ends = shape.connections.filter((c) => c.a === hub || c.b === hub).map((c) => (c.a === hub ? c.b : c.a)).filter(isEnd).sort((p, q) => p - q);
    const count = (...of: string[]) => ends.filter((id) => of.includes(systems.find((s) => s.id === id)!.class!)).length;
    return ends.length === 0 ? [] : [{ hub, systems: ends, hs: count("HS"), ls: count("LS"), ns: count("NS", "Pochven"), wh: 0 }];
  });
  return view(name, shape.homes, systems, links, unknowns, dead_ends);
}

const MAPS = { small, real: made("real", real.start), loops: made("loops", loops.start as Shape) };
export type MapName = keyof typeof MAPS;

class Shown {
  maps = $state.raw<Record<MapName, MapView>>(MAPS);
}
export const shown = new Shown();
const change = (name: string, by: (v: MapView) => MapView) =>
  (shown.maps = { ...shown.maps, [name]: by(shown.maps[name as MapName]) });

// ---- What can be done to them --------------------------------------------------
let next = 31002500;
/** As when somebody jumps through: an unknown system becomes a real one. */
export function jump(name: MapName) {
  const v = shown.maps[name];
  const u = v.unknowns[0];
  if (!u) return;
  const system = card(next++, `J${100000 + ((next * 7919) % 140000)}`, u.class ?? "C3", { statics: [{ code: "D845", class: "HS" }] });
  const systems = [...v.systems, system];
  const c = link([u.system, u.sig_id, system.id, null, { size: u.size ?? "L" }], `j${system.id}`, systems);
  change(name, () => withSignatures({ ...v, systems, connections: [...v.connections, c], unknowns: v.unknowns.slice(1) }));
}

export function reset(name: MapName) {
  change(name, () => MAPS[name]);
}

let active: MapName = "small";
function character(name: string, system_id: number, ship_type_name: string, ours: boolean): PresenceEntry {
  return {
    character_id: system_id, name, ours, online: true, system_id, system_name: null, ship_type_name, ship_name: null,
    location_hidden: false, ship_hidden: false, last_heard_at: now, stale: false,
  };
}
function presence(): Presence {
  const at = active === "small" ? [C.home, C.c5b, C.c1] : MAPS[active].systems.filter((s) => s.class?.startsWith("C")).slice(3, 9).map((s) => s.id);
  const who = ["Vera Lanthe", "Oskar Dremmel", "Ximena Roe", "Tuva Holt", "Bram Okoro", "Ines Vael"];
  return { map_id: active, characters: at.map((id, i) => character(who[i], id, ["Heron", "Loki", "Astero"][i % 3], i === 0)), offline: [] };
}
function kills() {
  const at = active === "small" ? [C.amamake, C.c5b] : MAPS[active].systems.slice(10, 13).map((s) => s.id);
  const systems = at.map((system_id, i) => ({ system_id, count: 2 + i, latest_at: now - (8 + 40 * i) * 60_000, newest: [] }));
  return { map_id: active, feed: { state: { kind: "Reading", latest_at: now }, danger: false }, systems, warnings: [] };
}
export function activate(name: MapName) {
  active = name;
  void events.presence.emit(presence());
  void events.kills.emit(kills() as never);
}

let picks = 0;
/** What a command returns. */
export function answer(cmd: string, payload?: unknown): unknown {
  const args = (payload ?? {}) as { mapId: string; systemId: number | null };
  switch (cmd) {
    case "get_presence":
      return presence();
    case "get_kills":
      return kills();
    case "get_destinations":
      return { map_id: null, start: null, preference: "Shorter", may_edit_map_wide: false, list: [], picked: null };
    case "get_maps":
      return { maps: [] };
    case "get_characters":
      return { characters: [], login: null, gated_maps_without_character: [] };
    case "search_systems":
      return [];
    case "select_system":
      picks++;
      change(args.mapId, (v) => ({ ...v, selected: args.systemId, picks }));
      return picks;
    default:
      return null;
  }
}
