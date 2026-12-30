/** Hand-made maps for tests: systems by number, and the connections between them. */
import type { WebMap } from "../web";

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
