// PROTOTYPE (#227), throwaway: never merge. Fake map data and a mocked
// Tauri backend, so the real app runs in a browser with EVE-Scout imports
// on it. Imports carry a prototype-only `source` the real view model
// doesn't have yet.
import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  ConnectionLine,
  MapView,
  SignatureLine,
  SystemCard,
} from "../lib/bindings";

export const VARIANTS = ["A", "B", "C"] as const;
export type Variant = (typeof VARIANTS)[number];
export const VARIANT_NAMES: Record<Variant, string> = {
  A: "Line style + map-corner credit",
  B: "Dog-badged hubs + grouped dead ends + dimmed layer",
  C: "Dimmed layer + legend",
};

export const variant: Variant = (() => {
  const v = new URLSearchParams(location.search).get("variant");
  return (VARIANTS as readonly string[]).includes(v ?? "") ? (v as Variant) : "A";
})();

/** Where an imported connection came from: `/source` in the map. */
export type Source = { id: string; eol_by_scout: boolean };

export function sourceOf(line: ConnectionLine): Source | null {
  return (line as ConnectionLine & { source?: Source }).source ?? null;
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const now = Date.now();
export const lastFetch = now - 2 * MIN - 13_000;

const THERA = 31000005;
const TURNUR = 30002086;
const HOME = 31001234;
const J2 = 31002345;
const HEK = 30002053;
const AMAMAKE = 30002537;

const cards = new Map<number, SystemCard>();
const connections: ConnectionLine[] = [];
let nextSig = 100;

function system(id: number, name: string, cls: string, region: string, extra: Partial<SystemCard> = {}) {
  cards.set(id, {
    id,
    name,
    class: cls,
    region,
    statics: [],
    effect: null,
    label: null,
    notes: null,
    home: false,
    pinned: false,
    signatures: [],
    offered_for_removal: [],
    ...extra,
  });
}

function sigId(): string {
  const n = nextSig++;
  const l = (i: number) => String.fromCharCode(65 + ((n * 7 + i * 3) % 26));
  return `${l(0)}${l(1)}${l(2)}-${String(100 + ((n * 37) % 900))}`;
}

const TYPES: Record<string, { type: string; size: "S" | "M" | "L" | "XL"; life: number }> = {
  HS: { type: "Q063", size: "M", life: 16 },
  LS: { type: "V898", size: "L", life: 16 },
  NS: { type: "E587", size: "XL", life: 16 },
  C1: { type: "F135", size: "M", life: 16 },
  C2: { type: "T405", size: "L", life: 16 },
  C3: { type: "M164", size: "L", life: 16 },
  C4: { type: "L031", size: "XL", life: 16 },
  C5: { type: "T458", size: "XL", life: 16 },
  C6: { type: "M267", size: "XL", life: 16 },
};

/** One connection; `source` set means it is imported. */
function connect(
  hub: number,
  far: number,
  opts: { source?: string; ageH?: number; scoutEol?: boolean; memberEol?: boolean; collapsed?: boolean } = {},
) {
  const farCard = cards.get(far)!;
  const t = TYPES[farCard.class ?? "HS"] ?? TYPES.HS;
  const hubSig = sigId();
  const farSig = sigId();
  const a = Math.min(hub, far);
  const b = Math.max(hub, far);
  const created = now - (opts.ageH ?? 3) * HOUR;
  let expires = created + (t.life + 1) * HOUR;
  if (opts.scoutEol) expires = now + 2 * HOUR + 40 * MIN;
  const hubEnd = {
    system: hub,
    sig_id: hubSig,
    hole_type: t.type,
    details: { lifetime_minutes: t.life * 60, max_mass_kg: 2e9, max_jump_mass_kg: 3e8, class: farCard.class, size: t.size },
    founding: !!opts.source,
    claimable: [],
    conflict: false,
  };
  const farEnd = {
    system: far,
    sig_id: farSig,
    hole_type: "K162",
    details: null,
    founding: false,
    claimable: [],
    conflict: false,
  };
  const eol = opts.scoutEol
    ? { stage: "Eol4h" as const, at: expires - 4 * HOUR }
    : opts.memberEol
      ? { stage: "Eol4h" as const, at: now - 25 * MIN }
      : null;
  const line: ConnectionLine & { source?: Source } = {
    id: opts.source ? `${a}:${b}@${hub}/${hubSig}` : `${a}:${b}`,
    a,
    b,
    collapsed: !!opts.collapsed,
    a_wormhole: a === hub ? hubEnd : farEnd,
    b_wormhole: b === hub ? hubEnd : farEnd,
    first_seen: created,
    reported: { eol, mass: null, collapsed: opts.collapsed ? now - 10 * MIN : null },
    estimate: opts.collapsed
      ? null
      : eol
        ? { eol4h_at: eol.at, eol1h_at: eol.at + 3 * HOUR, expires_at: eol.at + 4 * HOUR }
        : { eol4h_at: expires - 4 * HOUR, eol1h_at: expires - HOUR, expires_at: expires },
    size: t.size,
  };
  if (opts.source) line.source = { id: opts.source, eol_by_scout: !!opts.scoutEol };
  connections.push(line);
  const sig = (id: string, other: number, cid: string, ht: string): SignatureLine => ({
    sig_id: id,
    scan_group: "Signature",
    group: "Wormhole",
    name: null,
    far_end: {
      connection_id: cid,
      hole_type: ht,
      system: { id: other, name: cards.get(other)!.name, class: cards.get(other)!.class, label: null, home: cards.get(other)!.home },
      collapsed: !!opts.collapsed,
      far_sig_id: null,
      founding: false,
    },
    unknown: false,
    can_lead_to: true,
    expires_at: null,
    eol_reported: eol,
    hole_type: ht,
    class: cards.get(other)!.class,
    conflict: [],
  });
  cards.get(hub)!.signatures.push(sig(hubSig, far, line.id, t.type));
  cards.get(far)!.signatures.push(sig(farSig, hub, line.id, "K162"));
}

// The member's own chain: home → C4 → Hek.
system(HOME, "J120450", "C3", "C-R00021", {
  home: true,
  statics: [{ code: "D845", class: "HS" }, { code: "N968", class: "C3" }],
  label: "Home",
});
system(J2, "J164710", "C4", "D-R00034", { statics: [{ code: "X877", class: "C4" }] });
system(HEK, "Hek", "HS", "Metropolis");
connect(HOME, J2, { ageH: 6 });
connect(J2, HEK, { ageH: 2 });

// Thera, reached from Hek: every Thera entry comes in.
system(THERA, "Thera", "Thera", "G-R00031", { effect: "Thera" });
system(TURNUR, "Turnur", "LS", "Metropolis", { effect: "Wolf-Rayet" });
system(AMAMAKE, "Amamake", "LS", "Heimatar");

const FAR: [string, string, string][] = [
  ["Jita", "HS", "The Forge"], ["Amarr", "HS", "Domain"], ["Dodixie", "HS", "Sinq Laison"],
  ["Rens", "HS", "Heimatar"], ["Perimeter", "HS", "The Forge"], ["Uedama", "HS", "The Citadel"],
  ["Tama", "LS", "The Citadel"], ["Rancer", "LS", "Sinq Laison"], ["Ahbazon", "LS", "Genesis"],
  ["Old Man Star", "LS", "Essence"], ["1DQ1-A", "NS", "Delve"], ["T5ZI-S", "NS", "Delve"],
  ["Y-OMTZ", "NS", "Fountain"], ["HED-GP", "NS", "Catch"], ["EC-P8R", "NS", "Pure Blind"],
  ["J105443", "C2", "B-R00008"], ["J211936", "C2", "B-R00011"], ["J100744", "C1", "A-R00002"],
  ["J133614", "C3", "C-R00019"], ["J151127", "C3", "C-R00023"], ["J005299", "C4", "D-R00041"],
  ["J222121", "C5", "E-R00027"], ["J163009", "C5", "E-R00030"], ["J104652", "C6", "F-R00030"],
  ["Ashab", "HS", "Domain"], ["Hulmate", "LS", "Tash-Murkon"], ["Huola", "LS", "The Bleak Lands"],
  ["Sendaya", "LS", "Lonetrek"], ["J145208", "C2", "B-R00004"], ["J110101", "C1", "A-R00004"],
  ["Ostingele", "HS", "Placid"], ["Egghelende", "LS", "Placid"],
];
let id = 30090000;
const farIds: number[] = [];
for (const [name, cls, region] of FAR) {
  system(++id, name, cls, region);
  farIds.push(id);
}

let entry = 48210;
connect(THERA, HEK, { source: String(++entry), ageH: 9, memberEol: true });
connect(THERA, AMAMAKE, { source: String(++entry), ageH: 4 });
farIds.slice(0, 22).forEach((f, i) =>
  connect(THERA, f, { source: String(++entry), ageH: 1 + (i % 12), scoutEol: i === 3 }),
);
// A member re-pointed this one: sourceless now.
connect(THERA, farIds[22], { ageH: 5 });
// A collapsed import, frozen.
connect(THERA, farIds[23], { source: String(++entry), ageH: 7, collapsed: true });

// Turnur comes in through Amamake.
connect(TURNUR, AMAMAKE, { source: String(++entry), ageH: 2 });
farIds.slice(24).forEach((f, i) => connect(TURNUR, f, { source: String(++entry), ageH: 2 + i }));
// Two more from Turnur to systems Thera already reaches.
connect(TURNUR, farIds[0], { source: String(++entry), ageH: 3 });
connect(TURNUR, farIds[11], { source: String(++entry), ageH: 8 });

const view: MapView = {
  map_id: "proto-map" as never,
  name: "Hole Control",
  homes: [HOME],
  systems: [...cards.values()].sort((p, q) => p.id - q.id),
  connections: connections.sort((p, q) => (p.id < q.id ? -1 : 1)),
  unknowns: [],
  selected: null,
  removal: null,
  prompts: [],
  classes: ["HS", "LS", "NS", "C1", "C2", "C3", "C4", "C5", "C6"],
};

export const HUBS = new Set([THERA, TURNUR]);

export function installMocks() {
  mockIPC(
    (cmd) => {
      switch (cmd) {
        case "get_installation":
          return { active_map: "proto-map", tor: { kind: "Ready" } };
        case "get_maps":
          return {
            maps: [
              {
                map_id: "proto-map",
                name: view.name,
                active: true,
                arrived: true,
                reachable_peers: 3,
                known_peers: 5,
                last_synced_at: now - 20_000,
                refusal: null,
                gated: false,
              },
            ],
          };
        case "get_active_map_view":
          return { map: view };
        case "get_characters":
          return { characters: [], login: null, gated_maps_without_character: [] };
        case "get_presence":
          return { map_id: "proto-map", characters: [] };
        case "get_active_map_peers":
          return { map_id: "proto-map", peers: [], gate: null };
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
