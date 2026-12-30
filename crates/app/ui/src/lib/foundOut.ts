/**
 * Which systems the unknown ones turned out to be (#688 D4). Both the web and
 * the playback ask this, so that a card starts where its place comes from.
 */
import { systemCardId, unknownCardId } from "./picture";

/** An unknown system that has become known. */
export interface Found {
  /** Its card, which is gone. */
  unknown: string;
  /** The card of the system it turned out to be. */
  system: string;
  /** The card of the system it was seen from. */
  owner: string;
  /** The line of the connection that says so. */
  line: string;
}

interface Claims {
  id: string;
  a: number;
  b: number;
  a_wormhole: { sig_id: string | null };
  b_wormhole: { sig_id: string | null };
}

/**
 * The unknown systems that have become known in the map with `connections`,
 * of those whose card `wasThere`. What each turned out to be is the far end
 * of the connection that claims its signature. By connection ID, as several
 * may claim one, or lead to the same system: the first that will do counts.
 */
export function foundOut(connections: readonly Claims[], wasThere: (unknown: string) => boolean): Found[] {
  return [...connections].sort((p, q) => (p.id < q.id ? -1 : p.id > q.id ? 1 : 0)).flatMap((c) =>
    ([[c.a, c.a_wormhole, c.b], [c.b, c.b_wormhole, c.a]] as const).flatMap(([system, { sig_id }, far]): Found[] => {
      if (sig_id === null) return [];
      const unknown = unknownCardId({ system, sig_id });
      return wasThere(unknown) ? [{ unknown, system: systemCardId(far), owner: systemCardId(system), line: c.id }] : [];
    }));
}
