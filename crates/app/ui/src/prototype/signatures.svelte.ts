// PROTOTYPE, throwaway: which signature leads into each system of the tree.
import type { DrawnMap } from "../lib/flow";
import type { Picture } from "../lib/picture";
import { params } from "./params.svelte";

/** One way into a system, as its card or its line says it. */
export interface WayIn {
  line: string;
  /** As shown: `ABC` or `ABC-123`. */
  sig: string;
  /** The signature that leads back, if it is to show and is known. */
  back: string | null;
  /** Over a line that isn't part of the tree. */
  loop: boolean;
  title: string;
}

class Signatures {
  #map = $state.raw<DrawnMap | null>(null);
  #picture = $state.raw<Picture | null>(null);

  show(map: DrawnMap, picture: Picture) {
    this.#map = map;
    this.#picture = picture;
  }

  readonly #ways = $derived.by(() => {
    const cards = new Map<number, WayIn[]>();
    const lines = new Map<string, { sig: string; back: string | null }>();
    const [map, picture] = [this.#map, this.#picture];
    if (!map || !picture) return { cards, lines };
    const connections = new Map(map.connections.map((c) => [c.id, c]));
    const systems = new Map(map.systems.map((s) => [s.id, s]));
    const short = (system: number, sig: string) => {
      if (params.length === "full") return sig;
      const letters = sig.slice(0, 3);
      const alike = systems.get(system)!.signatures.filter((s) => s.sig_id.startsWith(letters)).length > 1;
      return alike && params.alike === "full" ? sig : letters;
    };
    for (const { id, source, dashed } of picture.lines) {
      const c = connections.get(id);
      if (!c) continue;
      const [near, far] = c.a === Number(source) ? [c.a_wormhole, c.b_wormhole] : [c.b_wormhole, c.a_wormhole];
      const there = near.sig_id && short(near.system, near.sig_id);
      const back = far.sig_id && short(far.system, far.sig_id);
      const add = (to: number, from: typeof near, sig: string | null, backSig: string | null) => {
        if (sig === null) return;
        const title = `${from.sig_id} in ${systems.get(from.system)!.name} leads here`;
        const way = { line: id, sig, back: params.back === "yes" ? backSig : null, loop: dashed, title };
        cards.set(to, [...(cards.get(to) ?? []), way]);
      };
      if (!dashed) {
        add(far.system, near, there, back);
        if (there !== null) lines.set(id, { sig: there, back: params.back === "yes" ? back : null });
      } else if (params.loops !== "none") {
        add(far.system, near, there, null);
        if (params.loops === "both") add(near.system, far, back, null);
        const text = params.loops === "both" ? [there ?? "?", back ?? "?"].join(" / ") : there;
        if (text !== null && text !== "? / ?") lines.set(id, { sig: text, back: null });
      }
    }
    // The tree's own way in comes first.
    for (const ways of cards.values()) ways.sort((p, q) => Number(p.loop) - Number(q.loop));
    return { cards, lines };
  });

  into(system: number): readonly WayIn[] {
    return this.#ways.cards.get(system) ?? [];
  }

  on(line: string) {
    return params.variant === "D" ? (this.#ways.lines.get(line) ?? null) : null;
  }
}

export const signatures = new Signatures();
