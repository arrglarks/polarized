/**
 * PROTOTYPE (throwaway, #73): stub map data for the unknown-system variants.
 * In memory only; no Tauri.
 */
import type { ConnectionLine, MapView, SystemCard } from "../../lib/bindings";

/** An unknown system: the far side of an unclaimed Wormhole-group signature (ADR 0009). */
export interface Unknown {
  /** Signature key: `<system>/<sig>`. */
  key: string;
  /** The system the signature is in. */
  system: number;
  sig_id: string;
  hole_type: string | null;
  /** From the hole type's static data; null for K162 or no type. */
  leads_to: string | null;
  first_seen: number;
  eol: number | null;
  mass: "Reduced" | "Critical" | null;
}

const H = 3600_000;
const now = Date.now();

function card(
  id: number,
  name: string,
  cls: string,
  extra: Partial<SystemCard> = {},
): SystemCard {
  return {
    id,
    name,
    class: cls,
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

export const HOME = 31000005;
const AMAMAKE = 30002537;
const C5 = 31002200;
const C2 = 31001500;

function line(
  a: number,
  b: number,
  aSig: string | null,
  bSig: string | null,
  aType: string | null,
  hoursLeft: number | null,
  founding: string | null,
): ConnectionLine {
  const [lo, hi] = a < b ? [a, b] : [b, a];
  const wh = (system: number, sig: string | null, type: string | null) => ({
    system,
    sig_id: sig,
    hole_type: type,
    details: null,
  });
  return {
    id: founding ? `${lo}:${hi}@${founding}` : `${lo}:${hi}`,
    a: lo,
    b: hi,
    collapsed: false,
    a_wormhole: lo === a ? wh(a, aSig, aType) : wh(b, bSig, null),
    b_wormhole: lo === a ? wh(b, bSig, null) : wh(a, aSig, aType),
    first_seen: now - 3 * H,
    reported: { eol: null, mass: null, collapsed: null },
    estimate:
      hoursLeft === null
        ? null
        : { eol_at: now + (hoursLeft - 4) * H, expires_at: now + hoursLeft * H },
  };
}

export function initialView(): MapView {
  return {
    map_id: "prototype" as never,
    selected: HOME,
    systems: [
      card(HOME, "J104809", "C3", {
        home: true,
        region: "C-R00012",
        statics: [{ code: "D845", leads_to: "HS" }],
        label: "home",
      }),
      card(AMAMAKE, "Amamake", "LS", { region: "Heimatar" }),
      card(C5, "J213416", "C5", {
        statics: [{ code: "H296", leads_to: "C5" }],
        effect: "Pulsar",
      }),
      card(C2, "J160941", "C2", {
        statics: [
          { code: "D382", leads_to: "C2" },
          { code: "O477", leads_to: "C3" },
        ],
      }),
    ],
    connections: [
      line(HOME, AMAMAKE, null, null, null, 9, null),
      line(HOME, C5, "DKR-551", null, "H296", 14, `${HOME}/DKR-551`),
      line(C5, C2, "PLO-220", null, "C247", 2, `${C5}/PLO-220`),
    ],
  };
}

export function initialUnknowns(): Unknown[] {
  const u = (
    system: number,
    sig_id: string,
    hole_type: string | null,
    leads_to: string | null,
    age: number,
    extra: Partial<Unknown> = {},
  ): Unknown => ({
    key: `${system}/${sig_id}`,
    system,
    sig_id,
    hole_type,
    leads_to,
    first_seen: now - age * H,
    eol: null,
    mass: null,
    ...extra,
  });
  return [
    u(HOME, "QWE-482", "H296", "C5", 1),
    u(HOME, "BXN-117", "K162", null, 5, { eol: now - 1 * H }),
    u(HOME, "LMT-905", null, null, 0.2),
    u(C5, "ZKR-330", "U210", "LS", 2, { mass: "Reduced" }),
    u(C2, "VTA-221", null, null, 0.5),
  ];
}

/** What "Leads to" search finds in the prototype. */
export const SEARCHABLE: { id: number; name: string; class: string }[] = [
  { id: 30000142, name: "Jita", class: "HS" },
  { id: 30002537, name: "Amamake", class: "LS" },
  { id: 30002053, name: "Hek", class: "HS" },
  { id: 30003504, name: "Niarja", class: "Pochven" },
  { id: 31001500, name: "J160941", class: "C2" },
  { id: 31002200, name: "J213416", class: "C5" },
  { id: 31002777, name: "J121115", class: "C5" },
  { id: 31000410, name: "J005299", class: "C1" },
  { id: 31002801, name: "J135444", class: "C5" },
];

/** Resolves `u` to `target` in memory: the same edit as a jump (#72 §2). */
export function resolve(
  view: MapView,
  unknowns: Unknown[],
  u: Unknown,
  target: { id: number; name: string; class: string },
): { view: MapView; unknowns: Unknown[] } {
  const systems = view.systems.some((s) => s.id === target.id)
    ? view.systems
    : [...view.systems, card(target.id, target.name, target.class)];
  const hoursLeft = u.hole_type ? 16 : null;
  const conn = line(u.system, target.id, u.sig_id, null, u.hole_type, hoursLeft, u.key);
  conn.first_seen = u.first_seen;
  conn.reported = {
    eol: u.eol,
    mass: u.mass ? { mass: u.mass, at: u.first_seen } : null,
    collapsed: null,
  };
  return {
    view: { ...view, systems, connections: [...view.connections, conn] },
    unknowns: unknowns.filter((x) => x.key !== u.key),
  };
}

/** Stub lifetimes, in hours, for the hole types in the stub data. */
const LIFETIME: Record<string, number> = { H296: 24, U210: 24 };

/**
 * The hole to an unknown system as a connection line, so it draws with the
 * normal countdown and mass: estimated from the signature's hole type and
 * first seen, or from a reported EOL. A K162 or no type with no EOL report
 * has no estimate, like any connection with nothing to go on.
 */
export function unknownLine(u: Unknown): ConnectionLine {
  const life = u.hole_type ? LIFETIME[u.hole_type] : undefined;
  const estimate =
    u.eol !== null
      ? { eol_at: u.eol, expires_at: u.eol + 4 * H }
      : life !== undefined
        ? { eol_at: u.first_seen + (life - 4) * H, expires_at: u.first_seen + life * H }
        : null;
  return {
    id: `u:${u.key}`,
    a: u.system,
    b: u.system,
    collapsed: false,
    a_wormhole: { system: u.system, sig_id: u.sig_id, hole_type: u.hole_type, details: null },
    b_wormhole: { system: u.system, sig_id: null, hole_type: null, details: null },
    first_seen: u.first_seen,
    reported: { eol: u.eol, mass: u.mass ? { mass: u.mass, at: u.first_seen } : null, collapsed: null },
    estimate,
  };
}
