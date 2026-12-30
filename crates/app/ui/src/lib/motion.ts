/**
 * Motion: how an update of the map plays (#688 section 7), as a pure
 * function from the picture before, the picture after and a time to what
 * shows at that moment. It knows nothing of the layout that made the
 * pictures, nor of Svelte Flow, and has no clock of its own.
 */
import { alike, bend, between, distance, firstPart, pointsOn, reversed, shifted, straight } from "./lineRoute";
import {
  CARD,
  groupCardId,
  systemCardId,
  unknownCardId,
  type LineRoute,
  type Picture,
  type PictureLine,
  type Point,
  type UnknownRef,
} from "./picture";

/** What is on the map, whether or not its dead ends are folded. A
 * `MapView` is one. */
export interface MapContents {
  homes: readonly number[];
  systems: readonly { id: number }[];
  connections: readonly {
    id: string;
    a: number;
    b: number;
    collapsed: boolean;
    /** Each end, and the signature claimed there. */
    a_wormhole: { sig_id: string | null };
    b_wormhole: { sig_id: string | null };
  }[];
  unknowns: readonly UnknownRef[];
  /** Each hub's dead ends, folded or not. */
  dead_ends: readonly { hub: number; systems: readonly number[] }[];
}

/** The map, and the picture a layout made of it. */
export interface Scene {
  map: MapContents;
  picture: Picture;
}

/** What the member is looking at as an update arrives. */
export interface Looking {
  selected: number | null;
  /** The middle of the screen, as a point on the map. */
  middle: Point;
}

/** A card at one moment. */
export interface ShownCard extends Point {
  /** From 0 to 1, on top of whatever else dims it. */
  opacity: number;
  /** Below the other cards: it comes out from under one, or goes there. */
  under: boolean;
}

/** A line at one moment. Its `route` is the part to draw. */
export interface ShownLine extends PictureLine {
  /** From 0 to 1, on top of whatever else dims it. */
  opacity: number;
  labelOpacity: number;
  /** The route it is growing along, and how much of that is drawn (0 to 1). */
  whole: LineRoute;
  grown: number;
}

/** What shows at one moment. It is a picture too, with the cards and lines
 * that are still fading in it. */
export interface Moment extends Picture {
  cards: Readonly<Record<string, ShownCard>>;
  lines: readonly ShownLine[];
  /** The IDs of the cards and lines marked as new (#688 D39). A folded
   * group's or an unknown system's card and its line share one. */
  marked: ReadonlySet<string>;
  /** How far the view has moved along with the cards held still on screen
   * (#688 D42), in px on the map, since the map was first shown. It goes on
   * from one update to the next. */
  view: Point;
}

type Shown = Pick<Moment, "cards" | "lines">;

/** How long an update plays, in ms (#688 D36). What goes is gone halfway. */
const PLAYS = 500;
/** How long what is new stays marked, in ms (#688 D39). */
const MARKED = 3000;

/** What plays, and from when. */
interface Playing {
  movement: Movement;
  start: number;
}

/** What the view does. */
interface Hold {
  /** The card held still; `null` if the view stays where it is. */
  card: string | null;
  /** Whether it is a hub being unfolded or folded. */
  hub: boolean;
  /** Where that card was, and how far the view had moved, at the start. */
  from: Point;
  view: Point;
}

const ORIGIN: Point = { x: 0, y: 0 };

/** What the map shows over time, from the last update on. */
export class Motion {
  readonly #scene: Scene;
  readonly #rest: Shown;
  /** `null` when nothing plays. */
  readonly #playing: Playing | null;
  /** Until when each marked card and line is. */
  readonly #marks: ReadonlyMap<string, number>;
  readonly #hold: Hold;

  private constructor(scene: Scene, playing: Playing | null, marks: ReadonlyMap<string, number>, hold: Hold) {
    this.#scene = scene;
    this.#rest = atRest(scene.picture);
    this.#playing = playing;
    this.#marks = marks;
    this.#hold = hold;
  }

  /** `scene` with nothing moving and nothing marked: a map just opened, or
   * one arranged in another way. */
  static still(scene: Scene): Motion {
    return new Motion(scene, null, new Map(), { card: null, hub: false, from: ORIGIN, view: ORIGIN });
  }

  /** From when on nothing moves. */
  get movesUntil(): number {
    return this.#playing ? this.#playing.start + PLAYS : -Infinity;
  }

  /** When after `now` the next mark goes; `Infinity` if none is left. */
  marksChange(now: number): number {
    return Math.min(Infinity, ...[...this.#marks.values()].filter((until) => until > now));
  }

  /**
   * The map has become `scene` at `now`. Everything goes on from where it is
   * at that moment (#688 D40). With `reducedMotion` it is in its new place
   * at once, with the same marks (#688 D43). One card is held still on
   * screen, by what the member is `looking` at (#688 D42); without that, the
   * view stays where it is.
   */
  update(
    scene: Scene,
    now: number,
    { reducedMotion = false, looking = null }: { reducedMotion?: boolean; looking?: Looking | null } = {},
  ): Motion {
    const shown = new Set([...Object.keys(scene.picture.cards), ...scene.picture.lines.map((l) => l.id)]);
    const marks = new Map([...this.#marks].filter(([id, until]) => shown.has(id) && until > now));
    for (const id of newOn(scene.map, this.#scene)) {
      if (shown.has(id)) marks.set(id, now + MARKED);
    }
    let playing = now < this.movesUntil ? this.#playing : null;
    let hold = this.#hold;
    // A push that moves nothing leaves what is moving alone.
    if (!samePicture(scene.picture, this.#scene.picture)) {
      const movement = new Movement(this.#shownAt(now), this.#scene.map, scene);
      playing = movement.moves ? { movement, start: now } : null;
      let hubs = hubsChanged(this.#scene, scene);
      // Something else has changed while a hub's dead ends are on their way.
      if (hubs.length === 0 && now < this.movesUntil && this.#hold.hub) hubs = [this.#hold.card!];
      const held = looking && heldCard(looking, hubs, scene.map, movement.stays);
      hold = {
        card: held,
        hub: held !== null && hubs.includes(held),
        from: held === null ? ORIGIN : movement.stays.get(held)!,
        view: this.at(now).view,
      };
    }
    if (reducedMotion) playing = null;
    return new Motion(scene, playing, marks, hold);
  }

  /** The view follows nothing from `now` until the next update: the user has
   * moved it (#688 D42). */
  letGo(now: number): Motion {
    const hold = { card: null, hub: false, from: ORIGIN, view: this.at(now).view };
    return new Motion(this.#scene, this.#playing, this.#marks, hold);
  }

  at(now: number): Moment {
    const marked = [...this.#marks].filter(([, until]) => now < until).map(([id]) => id);
    const shown = this.#shownAt(now);
    const { card, from, view } = this.#hold;
    const by = card === null ? ORIGIN : apart(shown.cards[card], from);
    return { ...shown, marked: new Set(marked), view: { x: view.x + by.x, y: view.y + by.y } };
  }

  #shownAt(now: number): Shown {
    if (this.#playing === null || now >= this.movesUntil) return this.#rest;
    return this.#playing.movement.at((now - this.#playing.start) / PLAYS);
  }
}

/** The cards of the hubs whose dead ends are folded in one of the two scenes
 * and open in the other. */
function hubsChanged(before: Scene, after: Scene): string[] {
  const had = new Set(before.map.dead_ends.map((g) => g.hub));
  const folds = ({ picture }: Scene, hub: number) => groupCardId(hub) in picture.cards;
  return after.map.dead_ends
    .filter(({ hub }) => had.has(hub) && folds(before, hub) !== folds(after, hub))
    .map(({ hub }) => systemCardId(hub));
}

/**
 * The card to hold still (#688 D42): one of the `hubs` being unfolded or
 * folded, or else the selected system, or else the home nearest to the
 * middle of the screen. It has to be one of those that stay on the map,
 * given with where they are as the update arrives; `null` if none is.
 */
function heldCard(
  { selected, middle: near }: Looking,
  hubs: string[],
  { homes }: MapContents,
  stays: ReadonlyMap<string, Point>,
): string | null {
  const far = (id: string) => distance(middle(stays.get(id)!), near);
  for (const cards of [hubs, selected === null ? [] : [systemCardId(selected)], homes.map(systemCardId)]) {
    const [nearest] = cards.filter((id) => stays.has(id)).sort((p, q) => far(p) - far(q));
    if (nearest !== undefined) return nearest;
  }
  return null;
}

function atRest({ cards, lines }: Picture): Shown {
  return {
    cards: Object.fromEntries(
      Object.entries(cards).map(([id, { x, y }]) => [id, { x, y, opacity: 1, under: false }]),
    ),
    lines: lines.map((line) => ({ ...line, opacity: 1, labelOpacity: 1, whole: line.route, grown: 1 })),
  };
}

function samePicture(p: Picture, q: Picture): boolean {
  return p === q || (sameCards(p.cards, q.cards) && JSON.stringify(p.lines) === JSON.stringify(q.lines));
}

function sameCards(p: Picture["cards"], q: Picture["cards"]): boolean {
  const ids = Object.keys(p);
  return ids.length === Object.keys(q).length && ids.every((id) => q[id] && samePoint(p[id], q[id]));
}

function samePoint(p: Point, q: Point): boolean {
  return p.x === q.x && p.y === q.y;
}

function sameRoute(p: LineRoute, q: LineRoute): boolean {
  return JSON.stringify(p) === JSON.stringify(q);
}

/**
 * The cards and lines that are new on the map in `after`, shown or not, and
 * the connections that have collapsed since `before` (#688 D39). It compares
 * the maps, not the pictures: unfolding and folding bring nothing new.
 */
function newOn(after: MapContents, before: Scene): string[] {
  const systems = new Set(before.map.systems.map((s) => s.id));
  const unknowns = new Set(before.map.unknowns.map(unknownCardId));
  const connections = new Map(before.map.connections.map((c) => [c.id, c]));
  return [
    ...after.systems.filter((s) => !systems.has(s.id)).map((s) => systemCardId(s.id)),
    ...after.unknowns.map(unknownCardId).filter((id) => !unknowns.has(id)),
    ...after.dead_ends
      .filter((g) => g.systems.some((s) => !systems.has(s)))
      .map((g) => groupCardId(g.hub))
      .filter((id) => !(id in before.picture.cards)),
    ...after.connections
      .filter((c) => {
        const old = connections.get(c.id);
        return !old || (c.collapsed && !old.collapsed);
      })
      .map((c) => c.id),
  ];
}

/**
 * The unknown systems of `before` that have become known in `after`: each
 * one's card ID (which is its line's too), with the card and the line that
 * take over from it. The connection that claims its signature says which
 * (#688 D4). It has none if that system's card was there already.
 */
function successors(
  before: MapContents,
  after: MapContents,
  isNew: (card: string) => boolean,
): Map<string, { card: string; line: string }> {
  const claims = new Map<string, { card: string; line: string }>();
  const byId = [...after.connections].sort((c, d) => (c.id < d.id ? -1 : 1));
  for (const { id, a, b, a_wormhole, b_wormhole } of byId) {
    for (const [near, sig_id, far] of [
      [a, a_wormhole.sig_id, b],
      [b, b_wormhole.sig_id, a],
    ] as const) {
      const claimed = sig_id === null ? null : unknownCardId({ system: near, sig_id });
      if (claimed === null || claims.has(claimed) || !isNew(systemCardId(far))) continue;
      claims.set(claimed, { card: systemCardId(far), line: id });
    }
  }
  const found = new Map<string, { card: string; line: string }>();
  const taken = new Set<string>();
  for (const u of before.unknowns) {
    const by = claims.get(unknownCardId(u));
    if (!by || taken.has(by.card)) continue;
    taken.add(by.card);
    found.set(unknownCardId(u), by);
  }
  return found;
}

/** The card each dead end, and each unknown system of one, is folded into
 * where that card is one of `cards`. */
function foldedInto(map: MapContents, cards: Picture["cards"]): Map<string, string> {
  const into = new Map<number, string>();
  for (const { hub, systems } of map.dead_ends) {
    const group = groupCardId(hub);
    if (group in cards) for (const s of systems) into.set(s, group);
  }
  return new Map([
    ...[...into].map(([s, group]) => [systemCardId(s), group] as const),
    ...map.unknowns.flatMap((u) => (into.has(u.system) ? [[unknownCardId(u), into.get(u.system)!] as const] : [])),
  ]);
}

/** Something that moves: what it is like once `t` (0 to 1) of the time has
 * passed, or `null` once it has gone. */
type Track<T> = (t: number) => T | null;

/** How a card gets into or out of the picture, if it wasn't in both. */
type Way = "there" | "out" | "back" | "fades";

/** From what shows at one moment to a new picture. */
class Movement {
  /** Whether any card or line changes its place, comes or goes. */
  readonly moves: boolean;
  /** The cards of the new picture that were there already, with where they
   * were. One that takes over from an unknown system was where that was. */
  readonly stays: ReadonlyMap<string, Point>;
  readonly #to: Shown;
  readonly #cards = new Map<string, Track<ShownCard>>();
  readonly #ways = new Map<string, Way>();
  readonly #lines: Track<ShownLine>[] = [];

  constructor(from: Shown, before: MapContents, to: Scene) {
    const { cards } = to.picture;
    this.#to = atRest(to.picture);

    const heirs = successors(before, to.map, (id) => id in cards && !(id in from.cards));
    // What takes over from an unknown system is there already, in its place.
    const old = new Map(
      Object.entries(from.cards).map(([id, card]) => [(!(id in cards) && heirs.get(id)?.card) || id, card]),
    );
    this.stays = new Map([...old].filter(([id]) => id in cards));
    const oldLines = new Map(
      from.lines.map((line) => {
        const heir = line.id in cards ? undefined : heirs.get(line.id);
        if (!heir) return [line.id, line];
        const own = (id: string) => (id === line.id ? heir.card : id);
        return [heir.line, { ...line, id: heir.line, source: own(line.source), target: own(line.target) }];
      }),
    );

    const moved = this.#moveCards(from, old, before, to);
    const drawn = new Set(to.picture.lines.map((l) => l.id));
    const going = [...oldLines.values()].filter((l) => !drawn.has(l.id));
    for (const line of going) this.#lines.push(this.#goingLine(line));
    let changed = going.length > 0;
    for (const line of this.#to.lines) {
      const was = oldLines.get(line.id);
      if (!was) {
        this.#lines.push(this.#newLine(line, old));
        changed = true;
        continue;
      }
      // The tree may now draw it from its other end.
      const start =
        was.source === line.target && was.target === line.source
          ? { ...was, source: line.source, target: line.target, whole: reversed(was.whole) }
          : was;
      const still = was.opacity === 1 && was.grown === 1 && sameRoute(start.whole, line.whole);
      this.#lines.push(still ? () => line : this.#movedLine(start, line, old));
      changed ||= !still;
    }
    this.moves = moved || changed;
  }

  at(t: number): Shown {
    const cards: [string, ShownCard][] = [];
    for (const [id, track] of this.#cards) {
      const card = track(t);
      if (card) cards.push([id, card]);
    }
    return { cards: Object.fromEntries(cards), lines: this.#lines.flatMap((track) => track(t) ?? []) };
  }

  /** Whether any card moves, comes or goes. */
  #moveCards(from: Shown, old: ReadonlyMap<string, ShownCard>, before: MapContents, to: Scene): boolean {
    const { cards } = this.#to;
    let moves = false;
    for (const [id, card] of Object.entries(cards)) {
      const was = old.get(id);
      if (!was) continue;
      this.#ways.set(id, "there");
      const still = was.opacity === 1 && samePoint(was, card);
      moves ||= !still;
      this.#cards.set(
        id,
        still
          ? () => card
          : (t) => {
              const e = eased(t);
              return { ...between(was, card, e), opacity: mix(was.opacity, 1, e), under: was.under };
            },
      );
    }

    // Under which card each dead end was folded, and which it goes back under.
    const out = foldedInto(before, from.cards);
    const back = foldedInto(to.map, cards);
    const taking = new Set<string>();
    for (const [id, was] of old) {
      if (id in cards) continue;
      moves = true;
      const group = back.get(id);
      if (group !== undefined) taking.add(group);
      this.#ways.set(id, group === undefined ? "fades" : "back");
      this.#cards.set(
        id,
        group === undefined
          ? (t) => (t >= 0.5 ? null : { ...was, opacity: was.opacity * (1 - 2 * t) })
          : (t) => ({
              ...between(was, this.#at(group, t), eased(t)),
              opacity: was.opacity * Math.min(1, 2 - 2 * t),
              under: true,
            }),
      );
    }

    const fresh = Object.keys(cards).filter((id) => !old.has(id));
    const roots = this.#roots(fresh);
    for (const id of fresh) {
      moves = true;
      const card = cards[id];
      const group = out.get(id);
      const root = roots.get(id);
      // Where it comes from, which may itself be moving, or be gone by then.
      const source =
        group === undefined
          ? root && ((t: number) => this.#at(root, t))
          : group in cards
            ? (t: number) => this.#at(group, t)
            : () => from.cards[group];
      if (source && !taking.has(id)) {
        this.#ways.set(id, "out");
        this.#cards.set(id, (t) => ({
          ...between(source(t), card, eased(t)),
          opacity: Math.min(1, 2 * t),
          under: true,
        }));
      } else {
        this.#ways.set(id, "fades");
        // A card that dead ends go back under is there as they arrive.
        const appears = taking.has(id) ? (t: number) => Math.max(0, 2 * t - 1) : (t: number) => t;
        this.#cards.set(id, (t) => ({ ...card, opacity: appears(t) }));
      }
    }
    return moves;
  }

  /** Where card `id` of the new picture is at `t`. */
  #at(id: string, t: number): ShownCard {
    return this.#cards.get(id)!(t)!;
  }

  /**
   * The card each of the `fresh` ones comes out from under: the nearest card
   * that was there, along the lines. Of several equally many lines away, the
   * one next to it in the new picture. None for a card that hangs on none.
   */
  #roots(fresh: string[]): Map<string, string> {
    const { cards, lines } = this.#to;
    const next = new Map<string, string[]>();
    for (const { source, target } of lines) {
      for (const [p, q] of [[source, target], [target, source]]) {
        const list = next.get(p);
        if (list) list.push(q);
        else next.set(p, [q]);
      }
    }
    const roots = new Map<string, string>();
    let left = fresh;
    for (;;) {
      const waiting = new Set(left);
      const found = left.flatMap((id) => {
        const near = (next.get(id) ?? []).filter((n) => !waiting.has(n));
        if (near.length === 0) return [];
        const nearest = near.reduce((p, q) => (distance(cards[q], cards[id]) < distance(cards[p], cards[id]) ? q : p));
        return [[id, roots.get(nearest) ?? nearest] as const];
      });
      if (found.length === 0) return roots;
      for (const [id, root] of found) roots.set(id, root);
      left = left.filter((id) => !roots.has(id));
    }
  }

  /** A line that goes: with a card that goes back under the folded one, or
   * else it fades in place. */
  #goingLine(line: ShownLine): Track<ShownLine> {
    const [source, target] = [line.source, line.target].map((id) => this.#cards.get(id));
    if (![line.source, line.target].some((id) => this.#ways.get(id) === "back") || !source || !target) {
      return (t) => {
        const left = 1 - 2 * t;
        return left <= 0 ? null : { ...line, opacity: line.opacity * left, labelOpacity: line.labelOpacity * left };
      };
    }
    const [from, to] = [source(0)!, target(0)!];
    return (t) => {
      // One end may fade in place, and be gone before the other arrives.
      const [p, q] = [source(t) ?? from, target(t) ?? to];
      const route = shifted(line.whole, apart(p, from), apart(q, to));
      return {
        ...line,
        ...grownTo(bend(route, straight(middle(p), middle(q)))(eased(t)), line.grown),
        opacity: line.opacity * Math.min(1, 2 - 2 * t),
        labelOpacity: line.labelOpacity * Math.max(0, 1 - 2 * t),
      };
    };
  }

  #newLine(line: ShownLine, old: ReadonlyMap<string, ShownCard>): Track<ShownLine> {
    const ends = [line.source, line.target];
    const ways = ends.map((id) => this.#ways.get(id));
    const labelOpacity = (t: number) => Math.max(0, (t - 0.6) / 0.4);
    // Its own route, as its cards on their way have it.
    const { cards } = this.#to;
    const follows = ends.some((id) => !old.has(id) || !samePoint(old.get(id)!, cards[id]));
    const by = (id: string, t: number) => apart(this.#at(id, t), cards[id]);
    const route = (t: number) =>
      follows ? shifted(line.whole, by(line.source, t), by(line.target, t)) : line.whole;
    if (ways.includes("out")) {
      // Straight between its two cards at first, as one is under the other.
      return (t) => {
        const [p, q] = ends.map((id) => middle(this.#at(id, t)));
        const shape = bend(straight(p, q), route(t))(eased(t));
        return { ...line, ...grownTo(shape, 1), opacity: Math.min(1, 2 * t), labelOpacity: labelOpacity(t) };
      };
    }
    if (ways.includes("fades")) {
      return (t) => {
        const opacity = Math.min(...ends.map((id) => this.#at(id, t).opacity));
        return { ...line, ...grownTo(route(t), 1), opacity, labelOpacity: Math.min(opacity, labelOpacity(t)) };
      };
    }
    return (t) => ({ ...line, ...grownTo(route(t), eased(t)), labelOpacity: labelOpacity(t) });
  }

  /** A line in both pictures, on another route: it bends, or fades over
   * where that looks wrong (#688 D38). */
  #movedLine(was: ShownLine, line: ShownLine, old: ReadonlyMap<string, ShownCard>): Track<ShownLine> {
    const route = bend(was.whole, line.whole);
    if (this.#jumps(was, line, old) || this.#passesBehind(line, route, old)) {
      return (t) => {
        const early = t < 0.5;
        const left = early ? Math.max(0, 1 - t / 0.35) : Math.max(0, (t - 0.65) / 0.35);
        return early
          ? { ...was, ...grownTo(was.whole, was.grown), dashed: line.dashed, opacity: was.opacity * left, labelOpacity: was.labelOpacity * left }
          : { ...line, opacity: left, labelOpacity: left };
      };
    }
    return (t) => {
      const e = eased(t);
      return {
        ...line,
        ...grownTo(route(e), mix(was.grown, 1, e)),
        label:
          was.label && line.label
            ? { ...between(was.label, line.label, e), shift: mixShift(was.label.shift, line.label.shift, e) }
            : line.label,
        opacity: mix(was.opacity, 1, e),
        labelOpacity: mix(was.label ? was.labelOpacity : 0, 1, e),
      };
    };
  }

  /** Whether `line`'s two cards stay put, but it goes more than `JUMP` px
   * off its old route. */
  #jumps(was: ShownLine, line: ShownLine, old: ReadonlyMap<string, ShownCard>): boolean {
    const { cards } = this.#to;
    if ([line.source, line.target].some((id) => distance(old.get(id) ?? cards[id], cards[id]) > 1)) return false;
    const [p, q] = alike(was.whole, line.whole).map((r) => pointsOn(r, CHECKED));
    return p.some((point, i) => distance(point, q[i]) > JUMP);
  }

  /** Whether bending takes `line` behind a card that neither its old nor its
   * new route passes behind. Cards that come or go don't count. */
  #passesBehind(line: ShownLine, route: (t: number) => LineRoute, old: ReadonlyMap<string, ShownCard>): boolean {
    const others = Object.entries(this.#to.cards).flatMap(([id, to]) => {
      const from = old.get(id);
      return from && id !== line.source && id !== line.target ? [{ from, to }] : [];
    });
    const lines = LOOKS.map((e) => ({ e, points: pointsOn(route(e), CHECKED) }));
    const boxes = lines.map(({ points }) => boxOf(points));
    const reach = boxOf(boxes.flatMap(([left, top, right, bottom]) => [{ x: left, y: top }, { x: right, y: bottom }]));
    return others.some(({ from, to }) => {
      if (
        Math.max(from.x, to.x) + CARD.width < reach[0] ||
        Math.min(from.x, to.x) > reach[2] ||
        Math.max(from.y, to.y) + CARD.height < reach[1] ||
        Math.min(from.y, to.y) > reach[3]
      ) {
        return false;
      }
      const behind = lines.map(({ e, points }) => isBehind(points, between(from, to, e)));
      return !behind[0] && !behind.at(-1) && behind.includes(true);
    });
  }
}

/** How far a line between two cards that stay put may move, in px. */
const JUMP = 25;
/** Points looked at on each curve of a line. */
const CHECKED = 16;
/** The moments a line's bend is looked at, as shares of the way. */
const LOOKS = [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1];

/** `route`, of which `grown` is drawn. */
function grownTo(whole: LineRoute, grown: number): Pick<ShownLine, "route" | "whole" | "grown"> {
  return { route: firstPart(whole, grown), whole, grown };
}

type Edges = [left: number, top: number, right: number, bottom: number];

function boxOf(points: Point[]): Edges {
  const [xs, ys] = [points.map((p) => p.x), points.map((p) => p.y)];
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** Whether the line through `points` passes behind the card at `card`. One
 * that only touches its edge doesn't. */
function isBehind(points: Point[], card: Point): boolean {
  const box: Edges = [card.x + 1, card.y + 1, card.x + CARD.width - 1, card.y + CARD.height - 1];
  return points.some((p, i) => i > 0 && crosses(points[i - 1], p, box));
}

/** Whether the piece from `p` to `q` has any part in `box`. */
function crosses(p: Point, q: Point, [left, top, right, bottom]: Edges): boolean {
  // How much of the piece is within the box's left and right, and its top and bottom.
  let [from, to] = [0, 1];
  for (const [at, by, low, high] of [
    [p.x, q.x - p.x, left, right],
    [p.y, q.y - p.y, top, bottom],
  ]) {
    if (by === 0) {
      if (at < low || at > high) return false;
      continue;
    }
    const [a, b] = [(low - at) / by, (high - at) / by];
    from = Math.max(from, Math.min(a, b));
    to = Math.min(to, Math.max(a, b));
  }
  return from <= to;
}

/** `t` from 0 to 1, starting and ending slowly. */
function eased(t: number): number {
  return t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2;
}

function mix(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function mixShift(p: readonly [number, number], q: readonly [number, number], t: number): [number, number] {
  return [mix(p[0], q[0], t), mix(p[1], q[1], t)];
}

/** How far `p` is from `q`, each way. */
function apart(p: Point, q: Point): Point {
  return { x: p.x - q.x, y: p.y - q.y };
}

/** The middle of `card`. */
function middle(card: Point): Point {
  return { x: card.x + CARD.width / 2, y: card.y + CARD.height / 2 };
}
