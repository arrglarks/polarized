/**
 * PROTOTYPE (#181), throwaway: what members see of a gated map. All state is
 * in memory; reload to reset. Follows the decisions in #149–#152 and #156.
 */

export type Entity = {
  kind: "corp" | "alliance";
  id: number;
  name: string;
  ticker: string;
  /** For a corp: its alliance, if any. */
  alliance?: number;
};

export const DIRECTORY: Entity[] = [
  { kind: "alliance", id: 99000001, name: "Low Orbit Collective", ticker: "LOCO" },
  { kind: "alliance", id: 99000002, name: "Hollow Sun Accord", ticker: "HSA" },
  { kind: "alliance", id: 99000003, name: "Meridian Compact", ticker: "MERC" },
  { kind: "corp", id: 98000001, name: "Polaris Wayfinders", ticker: "PWAY", alliance: 99000001 },
  { kind: "corp", id: 98000002, name: "Deep Rift Survey", ticker: "DRS", alliance: 99000001 },
  { kind: "corp", id: 98000003, name: "Signal Fire Logistics", ticker: "SFL", alliance: 99000002 },
  { kind: "corp", id: 98000004, name: "Quiet Lantern Industries", ticker: "QLI" },
  { kind: "corp", id: 98000005, name: "Cold Iron Prospectors", ticker: "CIP", alliance: 99000002 },
  { kind: "corp", id: 98000006, name: "Night Ledger", ticker: "NLDG" },
  { kind: "corp", id: 1000044, name: "School of Applied Knowledge", ticker: "SAK" },
];

export const entity = (id: number) => DIRECTORY.find((e) => e.id === id)!;

export function entityText(e: Entity): string {
  return e.kind === "corp" ? `${e.name} [${e.ticker}]` : `${e.name} <${e.ticker}>`;
}

export function affiliationText(corpId: number): string {
  const corp = entity(corpId);
  return corp.alliance ? `${corp.name} · ${entity(corp.alliance).name}` : corp.name;
}

/** An access policy: up to 16 corps and alliances. */
export type Policy = number[];
export const POLICY_MAX = 16;

export function passes(corpId: number, policy: Policy): boolean {
  const corp = entity(corpId);
  return policy.includes(corpId) || (corp.alliance !== undefined && policy.includes(corp.alliance));
}

const NOW = Date.now();
export const MIN = 60_000;
export const HOUR = 60 * MIN;
export const GRACE = 24 * HOUR;

/** How one gate character stands, as its own app or a peer sees it. */
export type Gate =
  | { kind: "passes"; checkedAt: number }
  /** ESI unreachable, but inside the 24 h grace from the last good check. */
  | { kind: "grace"; checkedAt: number }
  /** Not in the policy any more (or never). */
  | { kind: "notAllowed" }
  /** Never verified and ESI unreachable. */
  | { kind: "unverifiable" };

export type Character = {
  id: number;
  name: string;
  corp: number;
  /** Whether its separate scopeless gate login is held. */
  gateLogin: boolean;
  /** Last good affiliation check, or null if never. */
  checkedAt: number | null;
};

export type GateRefusal = "BadToken" | "NotAllowed" | "Unverifiable";

export type ProtoMap = {
  id: string;
  name: string;
  policy: Policy | null;
  arrived: boolean;
  /** Why peers refuse this member (joiner side), if they do. */
  refusal: GateRefusal | null;
  /** All our gate characters failed: dropped, local copy only. */
  dropped: boolean;
};

export type PeerChar = { id: number; name: string; corp: number; gate: Gate };
export type Peer = {
  address: string;
  state: "connected" | "unreachable" | "dropped";
  since: number;
  chars: PeerChar[];
};

export type Event = { at: number; text: string; level: "info" | "warn" | "bad" };

export const MAP_OPEN = "00000000000000000000000000000001";
export const MAP_GATED = "00000000000000000000000000000002";
export const MAP_JOINED = "00000000000000000000000000000003";

export const VARIANTS = [
  { key: "A", name: "Inline: gating folded into today's dialogs and menus" },
  { key: "B", name: "Guided: step-by-step setup, modal checks and alerts" },
  { key: "C", name: "Access hub: one panel per gated map" },
] as const;
export type VariantKey = (typeof VARIANTS)[number]["key"];

function initial() {
  return {
    variant: (new URLSearchParams(location.search).get("variant") ?? "A") as VariantKey,
    maps: [
      { id: MAP_OPEN, name: "Home chain", policy: null, arrived: true, refusal: null, dropped: false },
      {
        id: MAP_GATED,
        name: "Wayfinders",
        policy: [99000001, 98000004],
        arrived: true,
        refusal: null,
        dropped: false,
      },
    ] as ProtoMap[],
    active: MAP_GATED,
    chars: [
      { id: 1, name: "Ada Vey", corp: 98000001, gateLogin: true, checkedAt: NOW - 12 * MIN },
      { id: 2, name: "Kael Morrow", corp: 1000044, gateLogin: false, checkedAt: null },
      { id: 3, name: "Rin Tanaka", corp: 98000002, gateLogin: false, checkedAt: null },
    ] as Character[],
    /** switches[mapId] = character ids switched on. */
    switches: {
      [MAP_OPEN]: [1, 2],
      [MAP_GATED]: [1],
    } as Record<string, number[]>,
    peers: {
      [MAP_OPEN]: [
        { address: "q2mzt8wd…onion", state: "connected", since: NOW - 30 * MIN, chars: [] },
      ],
      [MAP_GATED]: [
        {
          address: "k3xq7mfa…onion",
          state: "connected",
          since: NOW - 50 * MIN,
          chars: [
            { id: 11, name: "Juno Brask", corp: 98000001, gate: { kind: "passes", checkedAt: NOW - 20 * MIN } },
            { id: 12, name: "Theo Marr", corp: 98000002, gate: { kind: "passes", checkedAt: NOW - 20 * MIN } },
          ],
        },
        {
          address: "vd2lp9tz…onion",
          state: "connected",
          since: NOW - 15 * MIN,
          chars: [
            { id: 13, name: "Sela Okonkwo", corp: 98000004, gate: { kind: "passes", checkedAt: NOW - 8 * MIN } },
          ],
        },
        { address: "ar7mm2qe…onion", state: "unreachable", since: NOW - 40 * MIN, chars: [] },
      ],
    } as Record<string, Peer[]>,
    esiDown: null as number | null,
    /** Per-map activity, newest first (variant C's log). */
    log: {
      [MAP_GATED]: [
        { at: NOW - 50 * MIN, text: "Juno Brask and Theo Marr checked: both pass.", level: "info" },
        { at: NOW - 15 * MIN, text: "Sela Okonkwo checked: passes.", level: "info" },
      ],
    } as Record<string, Event[]>,
    /** Toasts (A), alerts (B). */
    toasts: [] as (Event & { id: number })[],
    /** B: a blocking alert. */
    alert: null as null | { title: string; body: string; action?: string },
    /** C: hub open for this map. */
    hub: false,
    /** B: switch-on flow for this character in the active map. */
    gateFlow: null as null | { charId: number; mapId: string },
    nextId: 1,
    /** Increment to make listeners re-push to the real app's topics. */
    rev: 0,
  };
}

export const proto = $state(initial());

export function reset() {
  const variant = proto.variant;
  Object.assign(proto, initial(), { variant });
  proto.rev++;
}

export function setVariant(key: VariantKey) {
  proto.variant = key;
  const url = new URL(location.href);
  url.searchParams.set("variant", key);
  history.replaceState(null, "", url);
  proto.hub = false;
  proto.alert = null;
  proto.gateFlow = null;
}

export const now = () => Date.now();
export const map = (id: string) => proto.maps.find((m) => m.id === id)!;
export const activeMap = () => map(proto.active);
export const char = (id: number) => proto.chars.find((c) => c.id === id)!;
export const isOn = (charId: number, mapId: string) => (proto.switches[mapId] ?? []).includes(charId);
export const onChars = (mapId: string) => proto.chars.filter((c) => isOn(c.id, mapId));

/** How our own character stands against a gated map's policy, right now. */
export function ownGate(c: Character, policy: Policy): Gate {
  if (!passes(c.corp, policy)) return { kind: "notAllowed" };
  if (proto.esiDown !== null) {
    if (c.checkedAt !== null && now() - c.checkedAt < GRACE) return { kind: "grace", checkedAt: c.checkedAt };
    return { kind: "unverifiable" };
  }
  return { kind: "passes", checkedAt: c.checkedAt ?? now() };
}

export function agoText(at: number): string {
  const m = Math.round((now() - at) / MIN);
  if (m < 1) return "just now";
  if (m < 60) return `${m} min ago`;
  return `${Math.round(m / 60)} h ago`;
}

export function graceLeftText(checkedAt: number): string {
  const h = Math.max(0, Math.round((checkedAt + GRACE - now()) / HOUR));
  return `${h} h`;
}

export function say(mapId: string, text: string, level: Event["level"] = "info") {
  (proto.log[mapId] ??= []).unshift({ at: now(), text, level });
  const id = proto.nextId++;
  proto.toasts.push({ id, at: now(), text, level });
  if (level === "info") setTimeout(() => dismiss(id), 6000);
}

export function dismiss(id: number) {
  proto.toasts = proto.toasts.filter((t) => t.id !== id);
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The browser round trip of a scopeless gate login. */
export async function gateLogin(charId: number) {
  await wait(1200);
  char(charId).gateLogin = true;
}

/** The local check against a policy, through ESI affiliation. */
export async function checkLocally(charId: number, policy: Policy): Promise<Gate> {
  await wait(500);
  const c = char(charId);
  const gate = ownGate(c, policy);
  if (gate.kind === "passes") c.checkedAt = now();
  return gate;
}

export function setSwitch(charId: number, mapId: string, on: boolean) {
  const list = (proto.switches[mapId] ??= []);
  proto.switches[mapId] = on ? [...new Set([...list, charId])] : list.filter((id) => id !== charId);
  const m = map(mapId);
  if (on && m.dropped) {
    m.dropped = false;
    say(mapId, `${char(charId).name} switched on: syncing again.`);
  } else if (m.policy) {
    say(mapId, `${char(charId).name} switched ${on ? "on: shown to every member" : "off"}.`);
  }
  proto.rev++;
}

/** Names of the policy's corps and alliances, or IDs while ESI is down. */
export function policyNames(policy: Policy): string[] {
  return policy.map((id) => (proto.esiDown !== null ? `#${id}` : entityText(entity(id))));
}

export function createMap(name: string, policy: Policy | null, chars: number[] = []) {
  const id = String(proto.nextId++).padStart(32, "a");
  proto.maps.push({ id, name, policy, arrived: true, refusal: null, dropped: false });
  proto.switches[id] = chars;
  proto.peers[id] = [];
  proto.log[id] = [{ at: now(), text: policy ? "Gated map created." : "Map created.", level: "info" }];
  proto.active = id;
  proto.rev++;
  return id;
}

/** The invite the prototype pretends was pasted. */
export const JOIN_POLICY: Policy = [99000002, 98000001];
export function inviteKind(text: string): "gated" | "open" | null {
  const t = text.trim();
  if (!t) return null;
  return /open/i.test(t) ? "open" : "gated";
}

export function joinMap(text: string, chars: number[] = []) {
  const gated = inviteKind(text) === "gated";
  const existing = proto.maps.find((m) => m.id === MAP_JOINED);
  if (!existing) {
    proto.maps.push({
      id: MAP_JOINED,
      name: gated ? "Rift Night Ops" : "Open chain",
      policy: gated ? JOIN_POLICY : null,
      arrived: false,
      refusal: null,
      dropped: false,
    });
  }
  proto.switches[MAP_JOINED] = chars;
  proto.peers[MAP_JOINED] = [];
  proto.log[MAP_JOINED] = [{ at: now(), text: "Joined: waiting for the map to arrive.", level: "info" }];
  proto.active = MAP_JOINED;
  proto.rev++;
}

// ---------- Scenarios (the switcher's buttons) ----------

export const SCENARIOS = [
  { key: "refused", label: "Joiner refused" },
  { key: "peerDropped", label: "Peer dropped" },
  { key: "ownLeft", label: "Your alt left the corp" },
  { key: "lastLeft", label: "Your last character left" },
  { key: "esi", label: "ESI down / up" },
] as const;

let refusalTurn = 0;
const REFUSALS: GateRefusal[] = ["NotAllowed", "BadToken", "Unverifiable"];

export function runScenario(key: (typeof SCENARIOS)[number]["key"]) {
  switch (key) {
    case "refused": {
      // You joined Rift Night Ops with Ada; a member refuses you.
      joinMap("polarized:gated", [1]);
      const m = map(MAP_JOINED);
      m.refusal = REFUSALS[refusalTurn++ % REFUSALS.length];
      say(MAP_JOINED, `A member of ${m.name} refused you: ${refusalText(m.refusal, m.name).short}.`, "bad");
      break;
    }
    case "peerDropped": {
      proto.active = MAP_GATED;
      const p = proto.peers[MAP_GATED].find((p) => p.address.startsWith("vd2"))!;
      p.chars.forEach((c) => (c.gate = { kind: "notAllowed" }));
      p.state = "dropped";
      p.since = now();
      say(
        MAP_GATED,
        "Dropped vd2lp9tz…onion: Sela Okonkwo is no longer in an allowed corp or alliance. Tried again in 60 min.",
        "warn",
      );
      break;
    }
    case "ownLeft": {
      proto.active = MAP_GATED;
      const rin = char(3);
      if (!isOn(3, MAP_GATED)) {
        rin.gateLogin = true;
        rin.checkedAt = now() - 30 * MIN;
        proto.switches[MAP_GATED].push(3);
      }
      rin.corp = 1000044;
      proto.switches[MAP_GATED] = proto.switches[MAP_GATED].filter((id) => id !== 3);
      say(
        MAP_GATED,
        "Rin Tanaka left Deep Rift Survey, so it's switched off in Wayfinders. Members no longer see its jumps or where it is.",
        "warn",
      );
      break;
    }
    case "lastLeft": {
      proto.active = MAP_GATED;
      for (const id of proto.switches[MAP_GATED]) char(id).corp = 98000006;
      const names = proto.switches[MAP_GATED].map((id) => char(id).name).join(" and ");
      proto.switches[MAP_GATED] = [];
      map(MAP_GATED).dropped = true;
      say(
        MAP_GATED,
        `${names || "Your last character"} left the allowed corps. With no character in them, you're disconnected from Wayfinders: you keep your copy, but get no new updates.`,
        "bad",
      );
      if (proto.variant === "B")
        proto.alert = {
          title: "You're disconnected from Wayfinders",
          body: `${names} is no longer in Low Orbit Collective or Quiet Lantern Industries, and it was your last character on this gated map. You keep your copy of the map, but members won't sync with you. Switch on a character that is in one of them to get back in.`,
          action: "Choose a character",
        };
      break;
    }
    case "esi": {
      if (proto.esiDown === null) {
        proto.esiDown = now();
        // Make the grace period visible: Ada's last good check was 3 h ago.
        char(1).checkedAt = now() - 3 * HOUR;
        for (const p of proto.peers[MAP_GATED])
          for (const c of p.chars)
            if (c.gate.kind === "passes") c.gate = { kind: "grace", checkedAt: c.gate.checkedAt };
        say(
          MAP_GATED,
          "EVE servers unreachable: members checked in the last 24 h keep syncing; new ones wait.",
          "warn",
        );
      } else {
        proto.esiDown = null;
        char(1).checkedAt = now();
        for (const p of proto.peers[MAP_GATED])
          for (const c of p.chars)
            if (c.gate.kind === "grace") c.gate = { kind: "passes", checkedAt: now() };
        say(MAP_GATED, "EVE servers reachable again: everyone re-checked.");
      }
      break;
    }
  }
  proto.rev++;
}

// ---------- Words ----------

export function gateText(g: Gate): string {
  switch (g.kind) {
    case "passes":
      return `passes · checked ${agoText(g.checkedAt)}`;
    case "grace":
      return `EVE servers unreachable · passing on the check from ${agoText(g.checkedAt)}, ${graceLeftText(g.checkedAt)} left`;
    case "notAllowed":
      return "not in an allowed corp or alliance";
    case "unverifiable":
      return "can't be checked: EVE servers unreachable";
  }
}

export function refusalText(r: GateRefusal, mapName: string): { short: string; long: string } {
  switch (r) {
    case "NotAllowed":
      return {
        short: "a member says none of your characters is allowed",
        long: `A member of ${mapName} checked your characters and found none in an allowed corp or alliance. If you only just joined one, EVE can take up to an hour to show it; it's tried again then.`,
      };
    case "BadToken":
      return {
        short: "a member couldn't verify your gate login",
        long: `A member of ${mapName} couldn't verify a gate login of yours (it may have expired, or your clock may be wrong). Log in for gating again.`,
      };
    case "Unverifiable":
      return {
        short: "a member can't reach the EVE servers to check you",
        long: `A member of ${mapName} can't reach the EVE servers and has never checked your characters, so it won't let you in yet. It tries again on its own.`,
      };
  }
}

export const ANONYMITY_WARNING =
  "Every character you switch on for a gated map is shown to all its members and checked against these corps and alliances.";
