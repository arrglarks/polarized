/**
 * Checks a picture against the rules of #688. It works out what the map shows
 * with the app's own code, and shares nothing with the web but the picture.
 * What compares two pictures (R1 to R4) comes with the updates in #694.
 */
import type { MapView } from "../../bindings";
import { groupNodeId, unknownNodeId } from "../../flow";
import { folded } from "../../folding";
import { CARD } from "../../layout";
import type { Picture, WebMap } from "../web";
import { deadEnds, type Shape } from "./model";
import type { Card, Drawing, Line } from "./score";

/** What the app passes to the web for `s`. */
export function webMapOf(s: Shape): WebMap {
  return {
    homes: s.homes,
    systems: s.systems.map((id) => ({ id })),
    connections: s.connections,
    unknowns: s.unknowns,
    dead_ends: [...deadEnds(s)].map(([hub, systems]) => ({ hub, systems })),
    unfolded: s.unfolded,
  };
}

/** The same map with everything but the home list, whose order counts, listed in another order. */
export function inAnotherOrder(map: WebMap): WebMap {
  return {
    ...map,
    systems: [...map.systems].reverse(),
    connections: [...map.connections].reverse().map((c) => ({ ...c, a: c.b, b: c.a })),
    unknowns: [...map.unknowns].reverse(),
    dead_ends: [...map.dead_ends].reverse().map((d) => ({ ...d, systems: [...d.systems].reverse() })),
    unfolded: [...map.unfolded].reverse(),
  };
}

/** `map` as `picture` has it, with straight lines between the cards' middles. */
export function drawingOf(map: WebMap, picture: Picture): Drawing {
  const { view, groups } = folded(map as unknown as MapView, new Set(map.unfolded));
  const ends = [
    ...view.connections.map((c) => [c.id, String(c.a), String(c.b)]),
    ...groups.map((g) => [groupNodeId(g.hub), String(g.hub), groupNodeId(g.hub)]),
    ...view.unknowns.map((u) => [unknownNodeId(u), String(u.system), unknownNodeId(u)]),
  ];
  const ids = [
    ...view.systems.map((s) => String(s.id)),
    ...groups.map((g) => groupNodeId(g.hub)),
    ...view.unknowns.map(unknownNodeId),
  ];
  const placed = Object.keys(picture.cards);
  if (ids.length !== placed.length || ids.some((id) => !(id in picture.cards))) {
    throw new Error(`the map shows ${[...ids].sort()}, the picture ${placed.sort()}`);
  }
  const middle = (id: string) => ({
    x: picture.cards[id].x + CARD.width / 2,
    y: picture.cards[id].y + CARD.height / 2,
  });
  return {
    cards: ids.map((id): Card => ({ id, ...picture.cards[id], ...CARD })),
    lines: ends.map(([id, source, target]): Line => ({
      id, source, target, points: [middle(source), middle(target)],
    })),
    labels: [],
  };
}

/** What breaks R7 (no two cards overlap) or D8 (90 px between chains), a line each. */
export function broken(d: Drawing): string[] {
  const out: string[] = [];
  const chain = chainOf(d);
  for (const [i, p] of d.cards.entries()) {
    for (const q of d.cards.slice(0, i)) {
      const dx = Math.max(p.x, q.x) - Math.min(p.x + p.width, q.x + q.width);
      const dy = Math.max(p.y, q.y) - Math.min(p.y + p.height, q.y + q.height);
      if (dx < 0 && dy < 0) out.push(`R7: ${p.id} and ${q.id} overlap`);
      else if (chain.get(p.id) !== chain.get(q.id)) {
        const gap = Math.hypot(Math.max(0, dx), Math.max(0, dy));
        if (gap < 90) out.push(`D8: ${p.id} and ${q.id} are ${Math.round(gap)} px apart`);
      }
    }
  }
  return out;
}

/** A card of each card's chain, the same for all cards of the chain. */
function chainOf(d: Drawing): Map<string, string> {
  const chain = new Map(d.cards.map((c) => [c.id, c.id]));
  for (const l of d.lines) {
    const [from, to] = [chain.get(l.source)!, chain.get(l.target)!];
    for (const [id, c] of chain) if (c === from) chain.set(id, to);
  }
  return chain;
}
