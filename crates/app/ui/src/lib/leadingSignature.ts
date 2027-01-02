/**
 * The signature that leads into a system (#805): the one to warp to in a
 * system connected to it, to jump on. On the line to a known system, the tree
 * shows the one in the system before it, and the web those at both ends
 * (#806). An unknown system's card has its own.
 */
import type { DrawnMap } from "./flow";
import type { LeadingSignature } from "./picture";

/** The signature to warp to in system `from` for connection `line`. `null` if
 * it isn't known, or the line isn't a connection's. */
export type FindSignature = (line: string, from: number) => LeadingSignature | null;

/** The signatures of `map`'s connections. */
export function leadingSignatures(map: Pick<DrawnMap, "systems" | "connections">): FindSignature {
  const systems = new Map(map.systems.map((s) => [s.id, s]));
  const connections = new Map(map.connections.map((c) => [c.id, c]));
  return (line, from) => {
    const connection = connections.get(line);
    const system = systems.get(from);
    if (!connection || !system) return null;
    const { sig_id } = connection.a === from ? connection.a_wormhole : connection.b_wormhole;
    if (sig_id === null) return null;
    const letters = sig_id.slice(0, 3);
    const alike = system.signatures.some((s) => s.sig_id !== sig_id && s.sig_id.startsWith(letters));
    return { text: alike ? sig_id : letters, title: `${sig_id} in ${system.name} leads here` };
  };
}
