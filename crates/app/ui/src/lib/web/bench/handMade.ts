/**
 * Hand-made maps for tests: systems by number, and the connections between
 * them. And what tests with pictures of those have in common.
 */
import type { Point } from "../../picture";
import type { Picture, WebMap } from "../web";
import { drawingOf } from "./rules";
import { score } from "./score";

/**
 * A map of `systems` with a connection for each of `links`, whose ID is made
 * of its ends so that it stays the same from map to map; anything else as given.
 */
export function mapOf(systems: number[], links: [number, number][] = [], more: Partial<WebMap> = {}): WebMap {
  return {
    homes: [],
    systems: systems.map((id) => ({ id })),
    connections: links.map(([a, b]) => link(a, b)),
    unknowns: [],
    dead_ends: [],
    unfolded: [],
    ...more,
  };
}

/** A connection, claiming signature `a_sig` in `a` and `b_sig` in `b`. */
export function link(a: number, b: number, a_sig: string | null = null, b_sig: string | null = null): WebMap["connections"][0] {
  return { id: `${a}-${b}`, a, b, a_wormhole: { sig_id: a_sig }, b_wormhole: { sig_id: b_sig } };
}

/** Picture `p` with some cards elsewhere, as if other updates had put them there. */
export function withCards(p: Picture, cards: Record<string, Point>): Picture {
  return { ...p, cards: { ...p.cards, ...cards } };
}

/** The cards in both pictures that aren't where they were. */
export function moved(before: Picture, after: Picture): string[] {
  return Object.keys(before.cards).filter((id) => id in after.cards &&
    (before.cards[id].x !== after.cards[id].x || before.cards[id].y !== after.cards[id].y));
}

/** How often a line crosses another or passes behind a card in a `drawing` of `picture`: with straight lines, if not said otherwise. */
export function faults(map: WebMap, picture: Picture, drawing = drawingOf): number {
  const { crossings, behind } = score(drawing(map, picture));
  return crossings + behind;
}
