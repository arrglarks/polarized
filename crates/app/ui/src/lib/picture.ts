/**
 * A picture: what a layout hands over to be drawn (GLOSSARY "Layout"). It has
 * the place of every card, and every line's route and label spot, as plain
 * data. The map view draws it (`flow.ts`) and adds only what cards and lines
 * say and how they look.
 *
 * Both layouts and the web worker share this (#688 §10), so nothing in here,
 * nor in a layout, may import Svelte Flow, which wants a window (#688 D27).
 */

/** A spot on the map, in px. */
export interface Point {
  x: number;
  y: number;
}

/** Size of a card, in px. */
export const CARD = { width: 168, height: 64 } as const;

/** The middle of the card whose top-left corner is `card`. */
export function middleOf(card: Point): Point {
  return { x: card.x + CARD.width / 2, y: card.y + CARD.height / 2 };
}

/** A box on the map: its left, top, right and bottom edges. */
export type Box = readonly [left: number, top: number, right: number, bottom: number];

/** An unknown system, identified by its signature's system and sig ID. */
export interface UnknownRef {
  system: number;
  sig_id: string;
}

/** The key of unknown system `u`: `system/sig ID`. */
export function unknownKey(u: UnknownRef): string {
  return `${u.system}/${u.sig_id}`;
}

/** The ID of `system`'s card. */
export function systemCardId(system: number): string {
  return String(system);
}

/** The ID of the card with `hub`'s folded dead ends, and of the line to it. */
export function groupCardId(hub: number): string {
  return `group:${hub}`;
}

/** The ID of unknown system `u`'s card, and of the line to it. */
export function unknownCardId(u: UnknownRef): string {
  return `unknown:${unknownKey(u)}`;
}

/** The map as shown, as far as a layout has to know it. */
export interface ShownMap {
  /** Home systems in the map's home-list order. */
  homes: number[];
  systems: { id: number; pinned?: boolean }[];
  connections: { id: string; a: number; b: number; collapsed: boolean }[];
  unknowns: UnknownRef[];
  /** The hubs whose dead ends (`systems`) are folded into a card. Those are not
   * in the map's `systems`. */
  groups: { hub: number; systems?: readonly number[] }[];
}

/** One cubic Bézier curve, from where the one before it ended. */
export interface Curve {
  c1: Point;
  c2: Point;
  to: Point;
}

/** The way a line goes, from its source to its target. */
export interface LineRoute {
  from: Point;
  curves: Curve[];
}

/** Where a line's label goes: centred on a spot, then moved off it by
 * `shift`, in percent of its own width and height. */
export interface LabelSpot extends Point {
  shift: readonly [number, number];
}

export interface PictureLine {
  /** The connection's ID, or that of the unknown system's or group's card. */
  id: string;
  /** The IDs of the cards it runs between. */
  source: string;
  target: string;
  route: LineRoute;
  /** `null` for a line that never has a label. Whether there is one to show
   * is up to what it says. */
  label: LabelSpot | null;
  /** Drawn dashed whatever its state: the tree's connections outside the tree. */
  dashed: boolean;
}

export interface Picture {
  /** The top-left corner of each card, by its ID. */
  cards: Readonly<Record<string, Point>>;
  /** Every line, in the order they are drawn: later ones go over earlier ones. */
  lines: readonly PictureLine[];
}

/** Whether two pictures have the same cards, each in the same place. */
export function samePlaces(p: Picture["cards"], q: Picture["cards"]): boolean {
  const ids = Object.keys(p);
  return ids.length === Object.keys(q).length && ids.every((id) => Object.hasOwn(q, id) && samePoint(p[id], q[id]));
}

export function samePoint(p: Point, q: Point): boolean {
  return p.x === q.x && p.y === q.y;
}

export function sameRoute(p: LineRoute, q: LineRoute): boolean {
  return samePoint(p.from, q.from) && p.curves.length === q.curves.length && p.curves.every((c, i) =>
    samePoint(c.c1, q.curves[i].c1) && samePoint(c.c2, q.curves[i].c2) && samePoint(c.to, q.curves[i].to));
}

/** `route` as an SVG path. */
export function svgPath({ from, curves }: LineRoute): string {
  const at = ({ x, y }: Point) => `${x},${y}`;
  return [`M${at(from)}`, ...curves.map(({ c1, c2, to }) => `C${at(c1)} ${at(c2)} ${at(to)}`)].join(" ");
}
