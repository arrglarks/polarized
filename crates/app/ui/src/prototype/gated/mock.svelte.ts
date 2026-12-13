/**
 * PROTOTYPE (#181), throwaway: a fake Rust side. The real app's topics are
 * fed from `proto` in state.svelte.ts and re-pushed whenever it changes.
 */
import { mockIPC } from "@tauri-apps/api/mocks";
import {
  events,
  type MapEntry,
  type MapView,
  type PresenceEntry,
  type SignatureLine,
  type SystemCard,
  type ConnectionLine,
} from "../../lib/bindings";
import { char, isOn, map, proto } from "./state.svelte";

const NOW = Date.now();
const MIN = 60_000;

function sig(sig_id: string, name: string | null): SignatureLine {
  return {
    sig_id,
    scan_group: "Signature",
    group: "Wormhole",
    name,
    far_end: null,
    unknown: false,
    can_lead_to: true,
    expires_at: null,
    eol_reported: null,
    conflict: [],
  };
}

function sys(id: number, name: string, cls: string, extra: Partial<SystemCard> = {}): SystemCard {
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
    ...extra,
  };
}

function conn(a: number, as: string, ah: string, b: number, bs: string, bh: string): ConnectionLine {
  const end = (system: number, sig_id: string, hole_type: string, founding: boolean) => ({
    system,
    sig_id,
    hole_type,
    details: null,
    founding,
    claimable: [],
    conflict: false,
  });
  return {
    id: `${a}:${b}`,
    a,
    b,
    collapsed: false,
    a_wormhole: end(a, as, ah, true),
    b_wormhole: end(b, bs, bh, false),
    first_seen: NOW - 90 * MIN,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: { eol4h_at: NOW + 10 * 60 * MIN, eol1h_at: NOW + 13 * 60 * MIN, expires_at: NOW + 14 * 60 * MIN },
    size: "L",
  };
}

const H = 31000101, A = 31000202, B = 31000303, C = 30002053;

function view(mapId: string): MapView {
  return {
    map_id: mapId,
    name: map(mapId).name,
    homes: [H],
    systems: [
      sys(H, "J102030", "C2", {
        home: true,
        label: "Home",
        statics: [{ code: "D382", leads_to: "C2" }, { code: "N062", leads_to: "HS" }],
        signatures: [sig("ABC-123", "U210"), sig("XYZ-789", "N062")],
      }),
      sys(A, "J150401", "C5", { label: "Farm", signatures: [sig("AAH-001", "K162"), sig("ABB-102", "C247")] }),
      sys(B, "J200715", "C3", { signatures: [sig("BAA-201", "K162")] }),
      sys(C, "Hek", "HS", { region: "Metropolis", signatures: [sig("CBB-310", "K162")] }),
    ],
    connections: [
      conn(H, "ABC-123", "U210", A, "AAH-001", "K162"),
      conn(A, "ABB-102", "C247", B, "BAA-201", "K162"),
      conn(H, "XYZ-789", "N062", C, "CBB-310", "K162"),
    ],
    unknowns: [],
    selected: null,
    removal: null,
    prompts: [],
    classes: ["C2", "C5", "C3", "HS"],
  };
}

function maps(): { maps: MapEntry[] } {
  return {
    maps: proto.maps.map((m) => {
      const peers = proto.peers[m.id] ?? [];
      return {
        map_id: m.id,
        name: m.name,
        active: m.id === proto.active,
        arrived: m.arrived,
        reachable_peers: m.dropped ? 0 : peers.filter((p) => p.state === "connected").length,
        known_peers: peers.length,
        last_synced_at: NOW,
        // The gate refusals aren't in bindings yet; sharing.ts words them.
        refusal: (m.refusal ? { kind: m.refusal } : null) as MapEntry["refusal"],
      };
    }),
  };
}

const SYSTEMS = [H, A, B, C];
const SYSNAME: Record<number, string> = { [H]: "J102030", [A]: "J150401", [B]: "J200715", [C]: "Hek" };

function presence(): { map_id: string; characters: PresenceEntry[] } {
  const mapId = proto.active;
  const entry = (id: number, name: string, ours: boolean, i: number): PresenceEntry => ({
    character_id: id,
    name,
    ours,
    online: true,
    system_id: SYSTEMS[i % SYSTEMS.length],
    system_name: SYSNAME[SYSTEMS[i % SYSTEMS.length]],
    ship_type_name: ["Heron", "Procurer", "Sabre", "Tengu"][i % 4],
    ship_name: null,
    last_heard_at: NOW,
    stale: false,
  });
  const ours = proto.chars.filter((c) => isOn(c.id, mapId)).map((c, i) => entry(c.id, c.name, true, i));
  const m = map(mapId);
  const theirs = m.dropped
    ? []
    : (proto.peers[mapId] ?? [])
        .filter((p) => p.state === "connected")
        .flatMap((p) => p.chars.filter((c) => c.gate.kind === "passes" || c.gate.kind === "grace"))
        .map((c, i) => entry(c.id, c.name, false, i + 1));
  return { map_id: mapId, characters: [...ours, ...theirs].sort((x, y) => x.name.localeCompare(y.name)) };
}

function characters() {
  return {
    characters: proto.chars.map((c) => ({
      character_id: c.id,
      name: char(c.id).name,
      status: { kind: "Ok" },
      switches: proto.maps.map((m) => ({ map_id: m.id, on: isOn(c.id, m.id) })),
    })),
    login: null,
  };
}

export function install() {
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, any>;
      switch (cmd) {
        case "get_installation":
          return { active_map: proto.active, tor: { kind: "Ready" } };
        case "get_maps":
          return maps();
        case "get_active_map_view":
          return map(proto.active).arrived ? { map: view(proto.active) } : { map: null };
        case "get_presence":
          return presence();
        case "get_characters":
          return characters();
        case "get_active_map_peers":
          return { map_id: proto.active, peers: [] };
        case "set_active_map":
          proto.active = a.mapId;
          proto.hub = false;
          proto.rev++;
          return null;
        default:
          console.info("[prototype] ignored command", cmd, a);
          return null;
      }
    },
    { shouldMockEvents: true },
  );

  // Re-push every topic when the prototype's state changes.
  $effect.root(() => {
    $effect(() => {
      void proto.rev;
      void proto.active;
      queueMicrotask(() => {
        events.installation.emit({ active_map: proto.active, tor: { kind: "Ready" } });
        events.maps.emit(maps());
        events.activeMapView.emit(map(proto.active).arrived ? { map: view(proto.active) } : { map: null });
        events.presence.emit(presence());
        events.characters.emit(characters() as never);
      });
    });
  });
}
