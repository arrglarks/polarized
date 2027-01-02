// PROTOTYPE, throwaway: the states to try, and a stand-in for Rust that keeps
// them in memory. Switching, logging in and out and its questions all work.
import {
  events,
  type CharacterEntry,
  type Characters,
  type CharacterStatus,
  type CheckVerdict,
  type Installation,
  type JumpSource,
  type LoginPhase,
  type MapEntry,
  type MapSwitch,
  type PresenceShown,
  type SwitchOutcome,
} from "../lib/bindings";
import type { EsiError } from "./health";
import { params } from "./params.svelte";

const map = (map_id: string, name: string, gated = false): MapEntry => ({
  map_id,
  name,
  active: map_id === "home",
  arrived: true,
  reachable_peers: 2,
  known_peers: 3,
  last_synced_at: Date.now() - 60_000,
  refusal: null,
  gated,
  may_rename: true,
});

const ALL: PresenceShown = { location: true, ship: "WithName" };
const LOG: JumpSource = { kind: "Log" };
const ESI: JumpSource = { kind: "Esi", reason: "NoLog" };
const OK: CharacterStatus = { kind: "Ok" };
const OFFLINE: CharacterStatus = { kind: "Offline" };
const EXPIRED: CharacterStatus = { kind: "TokenExpired" };
/** EVE's servers haven't answered for `minutes`. */
const down = (minutes: number): EsiError => ({
  kind: "EsiError",
  retry_at: Date.now() + 50_000,
  since: Date.now() - minutes * 60_000,
});

interface Given {
  name: string;
  status?: CharacterStatus;
  on?: string[];
  source?: JumpSource;
  check?: CheckVerdict;
  needsLogin?: boolean;
  shown?: PresenceShown;
}
interface State {
  maps: MapEntry[];
  characters: CharacterEntry[];
  confirmed: boolean;
}

let nextId = 90000001;
function entry(maps: MapEntry[], g: Given): CharacterEntry {
  return {
    character_id: nextId++,
    name: g.name,
    status: g.status ?? OK,
    jump_source: g.source ?? null,
    needs_login_for_gating: g.needsLogin ?? false,
    switches: maps.map(
      (m): MapSwitch => ({
        map_id: m.map_id,
        on: g.on?.includes(m.map_id) ?? false,
        presence_shown: g.shown ?? ALL,
        gated: m.gated,
        check: m.gated ? (g.check ?? "Passes") : null,
      }),
    ),
  };
}
function state(maps: MapEntry[], given: Given[], confirmed = true): State {
  return { maps, characters: given.map((g) => entry(maps, g)), confirmed };
}

const home = map("home", "Home chain");
const corp = map("corp", "Corp chain", true);
const alt = map("alt", "Thera day trips");

export const SCENARIOS: Record<typeof params.scenario, { name: string; make: () => State }> = {
  few: {
    name: "All fine",
    make: () =>
      state(
        [home, corp, alt],
        [
          { name: "Anna Holloway", on: ["home", "corp"], source: LOG },
          { name: "Brannt Okaski", on: ["home"], source: ESI, shown: { location: true, ship: "Hidden" } },
          { name: "Cass Verrill", status: OFFLINE, on: ["corp"] },
          { name: "Dox Hauler", status: OFFLINE, on: ["alt"], check: "NotAllowed" },
        ],
        false,
      ),
  },
  brief: {
    name: "EVE's servers gone for 1 min",
    make: () =>
      state([home, corp], [
        { name: "Anna Holloway", status: down(1), on: ["home", "corp"], source: LOG },
        { name: "Brannt Okaski", status: OFFLINE, on: ["home"] },
      ]),
  },
  down: {
    name: "EVE's servers gone for 12 min",
    make: () =>
      state([home, corp], [
        { name: "Anna Holloway", status: down(12), on: ["home", "corp"], source: LOG },
        { name: "Brannt Okaski", status: down(12), on: ["home"] },
      ]),
  },
  unused: {
    name: "A map with nobody on",
    make: () =>
      state([home, corp, alt], [
        { name: "Anna Holloway", on: ["home", "corp"], source: LOG },
        { name: "Brannt Okaski", status: OFFLINE, on: ["home"] },
      ]),
  },
  expired: {
    name: "An expired login",
    make: () =>
      state([home, corp], [
        { name: "Anna Holloway", on: ["home", "corp"], source: LOG },
        { name: "Cass Verrill", status: EXPIRED, on: ["home"] },
      ]),
  },
  trouble: {
    name: "Several things wrong",
    make: () =>
      state(
        [home, corp, map("ally", "Alliance staging", true)],
        [
          { name: "Anna Holloway", on: ["home", "corp"], source: LOG },
          { name: "Brannt Okaski", on: ["home", "corp"], needsLogin: true, source: ESI },
          { name: "Cass Verrill", status: EXPIRED, on: ["home"] },
          { name: "Dox Hauler", status: down(1), check: "Unverifiable" },
        ],
      ),
  },
  none: { name: "No characters", make: () => state([home], []) },
  one: {
    name: "1 character, 1 map",
    make: () => state([home], [{ name: "Anna Holloway", on: ["home"], source: LOG }], false),
  },
  many: {
    name: "9 characters, 6 maps",
    make: () => {
      const maps = [home, corp, alt, map("evict", "Eviction"), map("ally", "Alliance staging", true), map("old", "Old hole")];
      return state(maps, [
        { name: "Anna Holloway", on: ["home", "corp", "ally"], source: LOG },
        { name: "Brannt Okaski", on: ["home", "evict"], source: ESI },
        { name: "Cass Verrill", status: OFFLINE, on: ["corp"] },
        { name: "Dox Hauler", status: OFFLINE, check: "NotAllowed" },
        { name: "Eska Tarn", on: ["home", "corp", "alt", "evict"], source: LOG },
        { name: "Fenn Ordway the Third of Jita", status: OFFLINE, on: ["home"] },
        { name: "Gila Moreau", status: EXPIRED, on: ["alt"] },
        { name: "Hale Scanner", on: ["evict"], source: LOG },
        { name: "Ines Roller", status: OFFLINE, on: ["home", "corp"] },
      ]);
    },
  },
};

let now = SCENARIOS[params.scenario].make();
let login: LoginPhase | null = null;
let cancel: (() => void) | null = null;
const NEW_NAMES = ["Jory Newcomer", "Kett Salvager", "Lumen Prospect"];

export function pick(scenario: typeof params.scenario) {
  cancel?.();
  now = SCENARIOS[scenario].make();
}

/** PROTOTYPE only: who is "picked in the browser" next; else a new character. */
export const browser = { picks: null as number | null };

function characters(): Characters {
  return structuredClone({
    characters: now.characters,
    login,
    gated_maps_without_character: now.maps
      .filter((m) => m.gated && !now.characters.some((c) => find(c, m.map_id).on))
      .map((m) => m.map_id),
  });
}
const push = () => void events.characters.emit(characters());
const find = (c: CharacterEntry, mapId: string) => c.switches.find((s) => s.map_id === mapId)!;
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function logIn(): Promise<CharacterEntry> {
  const picks = browser.picks;
  browser.picks = null;
  const cancelled = new Promise<never>((_, no) => {
    cancel = () => no({ kind: "Cancelled", message: "Cancelled" });
  });
  try {
    login = "WaitingForBrowser";
    push();
    await Promise.race([wait(3500), cancelled]);
    login = "SavingToKeychain";
    push();
    await Promise.race([wait(1000), cancelled]);
    let c = now.characters.find((c) => c.character_id === picks);
    if (c) {
      c.status = OK;
      c.needs_login_for_gating = false;
    } else {
      const names = now.characters.map((c) => c.name);
      const name = NEW_NAMES.find((n) => !names.includes(n)) ?? `Pilot ${nextId}`;
      c = entry(now.maps, { name, on: ["home"], source: LOG });
      now.characters = [...now.characters, c].sort((a, b) => a.name.localeCompare(b.name));
    }
    return structuredClone(c);
  } finally {
    login = null;
    cancel = null;
    push();
  }
}

async function setSwitch(id: number, mapId: string, on: boolean, force = false): Promise<SwitchOutcome> {
  const c = now.characters.find((c) => c.character_id === id)!;
  const s = find(c, mapId);
  const at = { character: c.name, map: now.maps.find((m) => m.map_id === mapId)!.name };
  if (on && s.gated) {
    await wait(900);
    if (s.check === "NotAllowed" || s.check === "Unverifiable") return { kind: s.check, ...at };
    if (c.status.kind === "TokenExpired" || c.needs_login_for_gating) return { kind: "NeedsLogin", ...at };
  }
  const others = c.switches.filter((o) => o.on && o.map_id !== mapId);
  if (on && others.length > 0 && !now.confirmed) {
    const maps = now.maps.filter((m) => m.map_id === mapId || others.some((o) => o.map_id === m.map_id));
    return { kind: "NeedsConfirmation", character: c.name, maps: maps.map((m) => m.name) };
  }
  const last = now.characters.filter((c) => find(c, mapId).on).length === 1;
  if (!on && s.gated && last && !force) return { kind: "NeedsLastOffConfirmation", ...at };
  s.on = on;
  push();
  return { kind: "Switched" };
}

export const settings: Pick<Installation, "kills" | "routes" | "eve_logs"> = {
  kills: { choice: "ShowAndWarn", warning_range: 3, max_warning_range: 10, sound: true, desktop_notification: false },
  routes: { preference: "Shorter", eol: "Eol4h", mass: "Reduced", smallest_hole: "Any" },
  eve_logs: { read: true, status: null, can_use_defaults: false, on_a_mac: true, notice: null },
};

/** What a command returns. */
export function answer(cmd: string, payload?: unknown): unknown {
  const args = (payload ?? {}) as { characterId: number; mapId: string; on: boolean; shown: PresenceShown };
  switch (cmd) {
    case "get_characters":
      return characters();
    case "get_maps":
      return { maps: now.maps };
    case "login_character":
      return logIn();
    case "cancel_login":
      cancel?.();
      return true;
    case "logout_character":
      now.characters = now.characters.filter((c) => c.character_id !== args.characterId);
      push();
      return null;
    case "set_character_switch":
      return setSwitch(args.characterId, args.mapId, args.on);
    case "switch_off_last_character":
      return setSwitch(args.characterId, args.mapId, false, true);
    case "confirm_shared_characters":
      now.confirmed = true;
      return null;
    case "set_presence_shown":
      find(now.characters.find((c) => c.character_id === args.characterId)!, args.mapId).presence_shown = args.shown;
      push();
      return null;
    case "get_kills":
      return { map_id: "home", feed: { state: { kind: "Reading", latest_at: Date.now() }, danger: false }, systems: [], warnings: [] };
    case "get_active_map_peers":
      return { map_id: "home", peers: [], gate: null, ownership: null };
    case "get_about":
      return { version: "prototype" };
    default:
      return null;
  }
}
