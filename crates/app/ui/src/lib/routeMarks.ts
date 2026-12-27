// The picked route's marks on the map (spec #614, B7): which cards and lines
// it goes over, and the tags where it leaves the map by gate. `withRoute`
// (`flow.ts`) puts them on the map.
import type { FullRoute } from "./bindings";
import { plural } from "./removal";

/** By Svelte Flow ID. */
export interface RouteMarks {
  cards: ReadonlySet<string>;
  /** Each with the card it is flown to. */
  lines: ReadonlyMap<string, string>;
  /** The tags under each card the route leaves by gate. More than one only
   * under a group card, which stands for many systems. */
  exits: ReadonlyMap<string, readonly string[]>;
  /** The card of the system pointed at in the ribbon. */
  pointed: string | null;
}

/** The marks of `route`, with the system `pointed` at. `cardOf` gives the
 * node ID of the card a system is on, or `null` if it has none. */
export function routeMarks(
  route: FullRoute | null,
  pointed: number | null,
  cardOf: (system: number) => string | null,
): RouteMarks {
  const systems = route?.systems ?? [];
  const cards = new Set<string>();
  const lines = new Map<string, string>();
  const exits = new Map<string, string[]>();
  /** The last card on the way, and the gates taken since. */
  let last: string | null = null;
  let gates = 0;
  systems.forEach(({ system_id, system_name, entered }, i) => {
    const card = cardOf(system_id);
    if (entered?.kind === "Gate") gates++;
    if (entered?.kind === "Connection" && card !== null) {
      lines.set(entered.id, card);
      // A group card's one line has the card's ID.
      for (const end of [last, card]) if (end !== null) lines.set(end, card);
    }
    const ends = card !== null || i === systems.length - 1;
    if (ends && gates > 0 && last !== null) {
      const tag = `${plural(gates, "gate")} → ${system_name}`;
      exits.set(last, [...(exits.get(last) ?? []), tag]);
    }
    if (card !== null) {
      cards.add(card);
      last = card;
      gates = 0;
    }
  });
  return { cards, lines, exits, pointed: pointed === null ? null : cardOf(pointed) };
}
