// PROTOTYPE (#390), throwaway. Fake kills, the settled warning rules
// (#389) in their simplest form, and which variant each surface shows.
import { clock } from "../lib/clock.svelte";
import { notices } from "../lib/noticeList.svelte";
import { connections, DEAD_IDS, idOf, movePilot, nameOf, pilots, resetPilots, THERA } from "./mock";

export const VARIANTS = ["A", "B", "C"] as const;
export type Variant = (typeof VARIANTS)[number];
export const VARIANT_NAMES: Record<Variant, string> = {
  A: "Closest to today's app",
  B: "Numbers first",
  C: "Everything in one place",
};
export const SURFACES = {
  card: { A: "Tab on the card's edge", B: "Strip inside the card", C: "Text beside the name" },
  panel: { A: "List under signatures", B: "Summary that expands", C: "3-hour timeline" },
  notice: { A: "Sentence, one box each", B: "Jump count first", C: "One box, a row each" },
  os: { A: "Same sentence", B: "Distance first", C: "One line per system" },
  settings: { A: "All shown, greyed out", B: "Unfolds, slider", C: "One 3-way choice" },
  network: { A: "Own section", B: "Feeds, one row each", C: "Where kills come from" },
} as const;
export type Surface = keyof typeof SURFACES;
export const SURFACE_KEYS = Object.keys(SURFACES) as Surface[];

const params = new URLSearchParams(location.search);
const valid = (v: string | null): Variant | null => ((VARIANTS as readonly string[]).includes(v ?? "") ? (v as Variant) : null);
const whole = valid(params.get("variant")) ?? "A";

export type FeedKind = "reading" | "shared" | "catching" | "taking" | "failing" | "blocked";
export const FEED_KINDS: Record<FeedKind, string> = {
  reading: "This member reads",
  shared: "Another member reads",
  catching: "Catching up",
  taking: "Waiting to take over",
  failing: "Not reached",
  blocked: "Blocked by zKillboard",
};

export const proto = $state({
  looks: Object.fromEntries(SURFACE_KEYS.map((s) => [s, valid(params.get(s)) ?? whole])) as Record<Surface, Variant>,
  show: true,
  warn: true,
  range: 3,
  sound: true,
  os: true,
  feed: "shared" as FeedKind,
  focused: true,
  /** Bumped to pan to `system` without selecting it. */
  centre: { system: 0, n: 0 },
  osNote: null as { title: string; body: string[]; n: number } | null,
  log: [] as string[],
});

export function setLook(surface: Surface | "all", v: Variant) {
  for (const s of surface === "all" ? SURFACE_KEYS : [surface]) proto.looks[s] = v;
  const url = new URL(location.href);
  const first = proto.looks.card;
  const same = SURFACE_KEYS.every((s) => proto.looks[s] === first);
  SURFACE_KEYS.forEach((s) => url.searchParams.delete(s));
  if (same) url.searchParams.set("variant", first);
  else SURFACE_KEYS.forEach((s) => url.searchParams.set(s, proto.looks[s]));
  history.replaceState(null, "", url);
}

export type Kill = { id: number; system: number; at: number; ship: string; npc: boolean; isk: number };
const MIN = 60_000;
export const RECENT = 180 * MIN;
export const YOUNG = 15 * MIN;
let nextKill = 131_204_377;

export const store = $state({ kills: [] as Kill[], pilots: 0 });

function kill(system: string, minutes: number, ship: string, isk: number, npc = false): Kill {
  return { id: nextKill++, system: idOf(system), at: Date.now() - minutes * MIN, ship, isk, npc };
}

function initial(): Kill[] {
  const busy: [string, number, boolean?][] = [
    ["Caracal", 38e6], ["Capsule", 12e3], ["Loki", 612e6], ["Sabre", 94e6], ["Capsule", 1.9e9], ["Venture", 1.1e6, true], ["Mobile Tractor Unit", 8.4e6],
    ["Gila", 402e6], ["Capsule", 10e3], ["Vexor Navy Issue", 141e6], ["Drake", 71e6, true], ["Catalyst", 2.2e6], ["Procurer", 31e6], ["Ishtar", 312e6],
  ];
  return [
    ...busy.map(([s, v, npc], i) => kill("Tama", 24 + i * 11, s, v, npc)),
    kill("J222121", 71, "Praxis", 288e6, true),
    kill("Hek", 160, "Badger", 14e6),
    kill("Rancer", 33, "Astero", 118e6), kill("Rancer", 34, "Capsule", 10e3), kill("Jita", 52, "Iteron Mark V", 1.3e9),
    kill("HED-GP", 95, "Muninn", 311e6), kill("Ahbazon", 140, "Tayra", 88e6),
  ];
}
store.kills = initial();

/** The recent kills of `systems`, newest first. */
export function killsOf(...systems: number[]): Kill[] {
  if (!proto.show) return [];
  return store.kills
    .filter((k) => systems.includes(k.system) && clock.now - k.at < RECENT)
    .sort((p, q) => q.at - p.at);
}

/** The fewest open connections from one of our characters, and who that is. */
export function nearest(system: number): { jumps: number; name: string } | null {
  void store.pilots;
  const jumps = new Map([[system, 0]]);
  const queue = [system];
  while (queue.length > 0) {
    const at = queue.shift()!;
    for (const c of connections) {
      if (c.collapsed || (c.a !== at && c.b !== at)) continue;
      const other = c.a === at ? c.b : c.a;
      if (jumps.has(other)) continue;
      jumps.set(other, jumps.get(at)! + 1);
      queue.push(other);
    }
  }
  return pilots
    .filter((p) => p.ours && jumps.has(idOf(p.at)))
    .map((p) => ({ jumps: jumps.get(idOf(p.at))!, name: p.name }))
    .sort((p, q) => p.jumps - q.jumps)[0] ?? null;
}

type Alerted = { warnedAt: number; alertJumps: number; dismissed: boolean };
const warned = new Set<number>();
const systems = $state<Record<number, Alerted>>({});

export type Warning = { system: number; name: string; kills: Kill[]; latest: Kill; jumps: number; who: string };

/** The systems that warn now, nearest first. */
export function warnings(): Warning[] {
  if (!proto.show || !proto.warn) return [];
  return Object.entries(systems)
    .filter(([, s]) => !s.dismissed)
    .flatMap(([id]) => {
      const system = Number(id);
      const near = nearest(system);
      const kills = killsOf(system).filter((k) => !k.npc && clock.now - k.at < YOUNG);
      if (!near || near.jumps > proto.range || kills.length === 0) return [];
      return [{ system, name: nameOf(system), kills, latest: kills[0], jumps: near.jumps, who: near.name }];
    })
    .sort((p, q) => p.jumps - q.jumps || q.latest.at - p.latest.at);
}

export function dismiss(system: number) {
  systems[system].dismissed = true;
}

/** Applies the alert rules to every kill not warned about yet. */
function check() {
  if (!proto.show || !proto.warn) return;
  const now = Date.now();
  const alerts = new Set<number>();
  for (const k of [...store.kills].sort((p, q) => p.at - q.at)) {
    if (warned.has(k.id) || k.npc || now - k.at >= YOUNG) continue;
    const near = nearest(k.system);
    if (!near || near.jumps > proto.range) continue;
    warned.add(k.id);
    const s = systems[k.system];
    if (!s || now - s.warnedAt >= YOUNG || near.jumps < s.alertJumps) {
      systems[k.system] = { warnedAt: now, alertJumps: near.jumps, dismissed: false };
      alerts.add(k.system);
    } else s.warnedAt = now;
  }
  if (alerts.size > 0) alert(warnings().filter((w) => alerts.has(w.system)));
}
setInterval(check, 1000);

function alert(list: Warning[]) {
  if (list.length === 0) return;
  const did = [proto.sound ? "sound" : null, proto.os && !proto.focused ? "OS notification" : null].filter(Boolean);
  log(`Alert for ${list.map((w) => w.name).join(", ")}: ${did.join(" + ") || "notice only"}`);
  if (proto.sound) blip();
  if (proto.os && !proto.focused) proto.osNote = { ...osText(list, proto.looks.os), n: Date.now() };
}

export function jumpsText(jumps: number, who: string): string {
  return jumps === 0 ? `where ${who} is` : `${jumps} ${jumps === 1 ? "jump" : "jumps"} from ${who}`;
}
export const killsText = (n: number) => `${n} ${n === 1 ? "kill" : "kills"}`;

function osText(list: Warning[], look: Variant): { title: string; body: string[] } {
  const w = list[0];
  const age = shortAge(w.latest.at, clock.now);
  if (list.length === 1) {
    if (look === "A") return { title: `${killsText(w.kills.length)} in ${w.name}`, body: [`${cap(jumpsText(w.jumps, w.who))}. Latest: ${w.latest.ship}, ${age} ago.`] };
    if (look === "B") return { title: `Kill ${jumpsText(w.jumps, w.who)}`, body: [`${w.latest.ship} in ${w.name}, ${age} ago`] };
    return { title: "Nearby kills", body: [row(w)] };
  }
  if (look === "A") return { title: `Kills in ${list.length} systems nearby`, body: [`Nearest: ${w.name}, ${jumpsText(w.jumps, w.who)}. Also ${list.slice(1).map((x) => x.name).join(" and ")}.`] };
  if (look === "B") return { title: `Kills nearby, closest ${jumpsText(w.jumps, w.who)}`, body: [list.map((x) => `${x.name} (${x.jumps})`).join(", ")] };
  return { title: "Nearby kills", body: list.slice(0, 3).map(row) };
}
const row = (w: Warning) => `${w.name}: ${killsText(w.kills.length)}, ${jumpsText(w.jumps, w.who)}`;
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

function blip() {
  const ctx = new AudioContext();
  const gain = ctx.createGain();
  gain.connect(ctx.destination);
  gain.gain.setValueAtTime(0.12, ctx.currentTime);
  gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.35);
  const o = ctx.createOscillator();
  o.frequency.setValueAtTime(660, ctx.currentTime);
  o.frequency.setValueAtTime(880, ctx.currentTime + 0.1);
  o.connect(gain);
  o.start();
  o.stop(ctx.currentTime + 0.36);
}

function log(line: string) {
  proto.log = [line, ...proto.log].slice(0, 5);
}

// ── What the drawer's buttons do ──────────────────────────────────────
const SHIPS: [string, number][] = [["Loki", 612e6], ["Sabre", 94e6], ["Stratios", 390e6], ["Capsule", 10e3], ["Heron", 1.8e6], ["Tengu", 740e6]];
let ship = 0;
export function land(...at: { system: string; minutes?: number; npc?: boolean }[]) {
  store.kills = [
    ...store.kills,
    ...at.map((k) => {
      const [name, isk] = SHIPS[ship++ % SHIPS.length];
      return kill(k.system, k.minutes ?? 3, name, isk, k.npc);
    }),
  ];
  check();
}
export function age(minutes: number) {
  store.kills = store.kills.map((k) => ({ ...k, at: k.at - minutes * MIN }));
  for (const s of Object.values(systems)) s.warnedAt -= minutes * MIN;
}
export function move(system: string) {
  movePilot(1, system);
  store.pilots++;
  check();
}
export function reset() {
  store.kills = initial();
  warned.clear();
  for (const id of Object.keys(systems)) delete systems[Number(id)];
  resetPilots();
  store.pilots++;
  proto.osNote = null;
  proto.log = [];
}
export function showOnMap(system: number) {
  proto.centre = { system, n: proto.centre.n + 1 };
}
/** The node a system is drawn as: its own card, or its hub's folded group. */
export function nodeOf(system: number, has: (id: string) => boolean): string {
  return has(String(system)) || !DEAD_IDS.includes(system) ? String(system) : `group:${THERA}`;
}
export function openLink(event: Event, url: string) {
  event.preventDefault();
  notices.show(`Prototype: this would open ${url}`, true);
}
export const killUrl = (k: Kill) => `https://zkillboard.com/kill/${k.id}/`;
export const systemUrl = (id: number) => `https://zkillboard.com/system/${id}/`;

// ── Words ─────────────────────────────────────────────────────────────
export function shortAge(at: number, now: number): string {
  const m = Math.max(0, Math.floor((now - at) / MIN));
  if (m < 1) return "<1 min";
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}
export function tinyAge(at: number, now: number): string {
  const m = Math.max(0, Math.floor((now - at) / MIN));
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`;
}
export function iskText(isk: number): string {
  if (isk >= 1e9) return `${(isk / 1e9).toFixed(1)}B`;
  if (isk >= 1e6) return `${Math.round(isk / 1e6)}M`;
  return `${Math.max(1, Math.round(isk / 1e3))}K`;
}
/** Hot while it could warn, warm for an hour, then quiet. */
export function heat(at: number, now: number): "hot" | "warm" | "cold" {
  return now - at < YOUNG ? "hot" : now - at < 60 * MIN ? "warm" : "cold";
}

export function feedText(): { state: string; help: string; danger: boolean } {
  if (!proto.show) return { state: "off", help: "Kills are off on this computer. Turn them on in Settings. Kills other members send are still passed on.", danger: false };
  switch (proto.feed) {
    case "reading":
      return { state: "reading, latest kill 1 min ago", help: "This computer reads zKillboard's feed for the map's other members.", danger: false };
    case "shared":
      return { state: "from another member, latest kill 1 min ago", help: "Another member reads zKillboard's feed and passes the kills on.", danger: false };
    case "catching":
      return { state: "catching up, 1 h 40 min to go", help: "Reading the last 3 hours of kills. Newer ones are still missing.", danger: false };
    case "taking":
      return { state: "no news for 2 min", help: "Nobody has sent kills for a while. This computer starts reading within a minute.", danger: false };
    case "failing":
      return { state: "not reached, latest kill 14 min ago", help: "zKillboard not reached: timed out. Trying again in 40 s. No other member is sending kills either.", danger: true };
    case "blocked":
      return { state: "blocked, latest kill 14 min ago", help: "zKillboard asked this computer to wait 12 min. No other member is sending kills either.", danger: true };
  }
}
