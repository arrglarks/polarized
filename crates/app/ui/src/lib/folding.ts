// EVE-Scout hubs' dead ends folded into one group card per hub (spec #131
// §12.3). Rust says which systems are each hub's dead ends and counts them
// (`MapView.dead_ends`); folded is the shared default, the same for every
// member. Unfolding is this viewer's own, like pan and zoom: it lives here,
// per map, for as long as the window is open, and nothing is written.
import type { DeadEnds, MapId, MapView } from "./bindings";
import { groupCardId, systemCardId } from "./picture";

/** What the map shows with every hub's dead ends folded but those of `unfolded`. */
export interface Folded {
  /** The view without the folded dead ends, their lines and unknown systems. */
  view: MapView;
  /** The groups folded into a card, ordered by hub. */
  groups: DeadEnds[];
  /** The groups unfolded, ordered by hub: each offers to fold again. */
  unfolded: DeadEnds[];
}

export function folded(view: MapView, unfolded: ReadonlySet<number>): Folded {
  const groups = view.dead_ends.filter((g) => !unfolded.has(g.hub));
  const open = view.dead_ends.filter((g) => unfolded.has(g.hub));
  if (groups.length === 0) return { view, groups, unfolded: open };
  const hidden = new Set(groups.flatMap((g) => g.systems));
  return {
    view: {
      ...view,
      systems: view.systems.filter((s) => !hidden.has(s.id)),
      connections: view.connections.filter((c) => !hidden.has(c.a) && !hidden.has(c.b)),
      unknowns: view.unknowns.filter((u) => !hidden.has(u.system)),
    },
    groups,
    unfolded: open,
  };
}

/**
 * The ID of the card `system` is on: its own, or the one its hub's dead ends
 * are folded into. `null` if it isn't on the map.
 */
export function cardOf({ view, groups }: Folded, system: number): string | null {
  if (view.systems.some((s) => s.id === system)) return systemCardId(system);
  const group = groups.find((g) => g.systems.includes(system));
  return group ? groupCardId(group.hub) : null;
}

/** A group's count per class, `2 HS · 1 NS`, leaving out classes it has none of. */
export function countsText(g: DeadEnds): string {
  return (
    [
      [g.hs, "HS"],
      [g.ls, "LS"],
      [g.ns, "NS"],
      [g.wh, "WH"],
    ] as const
  )
    .filter(([n]) => n > 0)
    .map(([n, cls]) => `${n} ${cls}`)
    .join(" · ");
}

/** The hubs each map has unfolded on this screen. */
export class Unfolded {
  #byMap = new Map<MapId, ReadonlySet<number>>();

  /** `mapId`'s unfolded hubs. A new set after each change, never changed in place. */
  of(mapId: MapId): ReadonlySet<number> {
    return this.#byMap.get(mapId) ?? new Set();
  }

  unfold(mapId: MapId, hub: number): void {
    this.#byMap.set(mapId, new Set([...this.of(mapId), hub]));
  }

  fold(mapId: MapId, hub: number): void {
    this.#byMap.set(mapId, new Set([...this.of(mapId)].filter((h) => h !== hub)));
  }
}

/** The app's one store, kept for as long as the window is open. */
export const unfoldedHubs = new Unfolded();
