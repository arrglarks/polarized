// PROTOTYPE (#390), throwaway. A fake map and a mocked Tauri backend.
import { mockIPC } from "@tauri-apps/api/mocks";
import { events, type ConnectionLine, type MapView, type Presence, type SignatureLine, type SystemCard } from "../lib/bindings";

const HOUR = 3_600_000;
const now = Date.now();
const MAP = "proto-map";

export const cards = new Map<number, SystemCard>();
export const connections: ConnectionLine[] = [];
const byName = new Map<string, number>();
export const idOf = (name: string) => byName.get(name)!;
export const nameOf = (id: number) => cards.get(id)?.name ?? String(id);

let nextId = 31000100;
function system(name: string, cls: string, region: string, extra: Partial<SystemCard> = {}, id = nextId++) {
  byName.set(name, id);
  cards.set(id, {
    id, name, class: cls, region, statics: [], effect: null, label: null, notes: null,
    home: false, pinned: false, hub: false, import_only: false, signatures: [], offered_for_removal: [],
    ...extra,
  });
  return id;
}

let sigs = 100;
function sigId() {
  const n = sigs++;
  const l = (i: number) => String.fromCharCode(65 + ((n * 7 + i * 3) % 26));
  return `${l(0)}${l(1)}${l(2)}-${String(100 + ((n * 37) % 900))}`;
}

function connect(from: string, to: string, opts: { entry?: string; ageH?: number; type?: string } = {}) {
  const [x, y] = [idOf(from), idOf(to)];
  const [a, b] = [Math.min(x, y), Math.max(x, y)];
  const created = now - (opts.ageH ?? 4) * HOUR;
  const end = (sys: number, type: string) => ({
    system: sys, sig_id: sigId(), hole_type: type, inferred_hole_type: null, possible_hole_types: null,
    class: null, no_type_fits: false, overridden_class: null, details: null, claimable: [], conflict: false,
  });
  const near = end(x, opts.type ?? "D845");
  const far = end(y, "K162");
  const expires = created + 24 * HOUR;
  const id = opts.entry ? `${a}:${b}@${x}/${near.sig_id}` : `${a}:${b}`;
  connections.push({
    id, a, b, collapsed: false,
    a_wormhole: a === x ? near : far, b_wormhole: b === x ? near : far,
    first_seen: created,
    reported: { eol: null, mass: null, collapsed: null } as never,
    estimate: { eol4h_at: expires - 4 * HOUR, eol1h_at: expires - HOUR, expires_at: expires },
    size: "L", size_inferred: false, size_given: false, overridden_size: null, warning: false,
    eve_scout_entry: opts.entry ?? null,
  });
  const line = (sys: number, other: number, w: typeof near): SignatureLine => ({
    sig_id: w.sig_id, scan_group: "Signature", group: "Wormhole", name: null,
    far_end: {
      connection_id: id, hole_type: w.hole_type,
      system: { id: other, name: nameOf(other), class: cards.get(other)!.class, label: null, home: cards.get(other)!.home } as never,
      size: "L", collapsed: false, far_sig_id: null, founding: false,
    },
    unknown: false, can_lead_to: true, expires_at: null, eol_reported: null, hole_type: w.hole_type,
    class: cards.get(other)!.class, size: "L", warning: false, conflict: [],
  });
  cards.get(x)!.signatures.push(line(x, y, near));
  cards.get(y)!.signatures.push(line(y, x, far));
}

system("J120450", "C3", "C-R00021", { home: true, label: "Home", statics: [{ code: "D845", class: "HS" }, { code: "N968", class: "C3" }] });
system("J164710", "C4", "D-R00034", { statics: [{ code: "X877", class: "C4" }, { code: "H900", class: "C5" }], effect: "Wolf-Rayet" });
system("J222121", "C5", "E-R00027", { statics: [{ code: "H296", class: "C5" }], effect: "Pulsar", label: "Farm" });
system("J104652", "C6", "F-R00030", { statics: [{ code: "W237", class: "C6" }] });
system("J133614", "C3", "C-R00019", { statics: [{ code: "U210", class: "LS" }] });
system("Tama", "LS", "The Citadel", {}, 30002813);
system("Hek", "HS", "Metropolis", { pinned: true }, 30002053);
system("Amamake", "LS", "Heimatar", {}, 30002537);
system("Thera", "Thera", "G-R00031", { hub: true }, 31000005);
connect("J120450", "J164710");
connect("J120450", "J222121", { type: "N968" });
connect("J222121", "J104652", { type: "V753" });
connect("J164710", "J133614", { type: "X877" });
connect("J164710", "Hek", { ageH: 2 });
connect("J133614", "Tama", { type: "U210", ageH: 1 });
connect("Thera", "Hek", { entry: "48211" });
connect("Thera", "Amamake", { entry: "48212" });
const DEAD: [string, string, string][] = [
  ["Jita", "HS", "The Forge"], ["Amarr", "HS", "Domain"], ["Dodixie", "HS", "Sinq Laison"], ["Rancer", "LS", "Sinq Laison"],
  ["Ahbazon", "LS", "Genesis"], ["1DQ1-A", "NS", "Delve"], ["HED-GP", "NS", "Catch"], ["J105443", "C2", "B-R00008"],
];
for (const [n, c, r] of DEAD) {
  system(n, c, r, { import_only: true });
  connect("Thera", n, { entry: String(48220 + cards.size) });
}
export const THERA = idOf("Thera");
export const DEAD_IDS = DEAD.map(([n]) => idOf(n));

let view: MapView = {
  map_id: MAP, name: "Hole Control", homes: [idOf("J120450")], may_edit_homes: true,
  systems: [...cards.values()].sort((p, q) => p.id - q.id),
  connections: connections.sort((p, q) => (p.id < q.id ? -1 : 1)),
  unknowns: [], selected: null, picks: 0, followed: null, removal: null, prompts: [],
  classes: ["HS", "LS", "NS", "C1", "C2", "C3", "C4", "C5", "C6"], sizes: ["S", "M", "L", "XL"],
  dead_ends: [{ hub: THERA, systems: DEAD_IDS, hs: 3, ls: 2, ns: 2, wh: 1 }],
  eve_scout_import: { on: true, changed_at: null },
};

export type Pilot = { id: number; name: string; ours: boolean; at: string; ship: string; shipName: string };
const START: Pilot[] = [
  { id: 1, name: "Arr", ours: true, at: "J164710", ship: "Heron", shipName: "Scout" },
  { id: 2, name: "Kesh Varr", ours: true, at: "J222121", ship: "Praxis", shipName: "Milk run" },
  { id: 3, name: "Dova Lin", ours: false, at: "Hek", ship: "Astero", shipName: "Boop" },
];
export const pilots: Pilot[] = START.map((p) => ({ ...p }));

function presence(): Presence {
  return {
    map_id: MAP, offline: [],
    characters: pilots.map((p) => ({
      character_id: p.id, name: p.name, ours: p.ours, online: true, system_id: idOf(p.at), system_name: p.at,
      ship_type_name: p.ship, ship_name: p.shipName, location_hidden: false, ship_hidden: false,
      last_heard_at: Date.now(), stale: false,
    })),
  };
}

export function movePilot(id: number, to: string) {
  pilots.find((p) => p.id === id)!.at = to;
  void events.presence.emit(presence());
}

export function resetPilots() {
  START.forEach((p, i) => (pilots[i].at = p.at));
  void events.presence.emit(presence());
}

export function installMocks() {
  mockIPC(
    (cmd, args) => {
      switch (cmd) {
        case "get_installation":
          return {
            active_map: MAP, tor: { kind: "Ready" },
            eve_scout: { state: { kind: "Fresh", fetched_at: now - 133_000 }, danger: false },
            updates: { check: true, new_version: null },
          };
        case "get_maps":
          return { maps: [{ map_id: MAP, name: view.name, active: true, arrived: true, reachable_peers: 3, known_peers: 5, last_synced_at: now - 20_000, refusal: null, gated: false }] };
        case "get_active_map_view":
          return { map: view };
        case "select_system": {
          const system = (args as { systemId: number | null }).systemId;
          view = { ...view, selected: system, picks: view.picks + 1 };
          void events.activeMapView.emit({ map: view });
          return view.picks;
        }
        case "get_characters":
          return { characters: [], login: null, gated_maps_without_character: [] };
        case "get_presence":
          return presence();
        case "get_active_map_peers":
          return {
            map_id: MAP, gate: null, ownership: null,
            peers: ["k3v9qa", "m0x7tz"].map((s, i) => ({
              address: s, short_address: s, state: { kind: "Connected" }, synced_at: now - 20_000 - i * 9_000, characters: [],
            })),
          };
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
