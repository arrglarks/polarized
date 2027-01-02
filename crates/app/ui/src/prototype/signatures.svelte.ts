// PROTOTYPE, throwaway: which signature leads into each system of the tree.
import type { DrawnMap } from "../lib/flow";
import { pointsOn } from "../lib/lineRoute";
import { CARD, type LabelSpot, type LineRoute, type Picture, type Point } from "../lib/picture";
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

/** E: a signature on a line where it meets a card. */
export interface Tag extends WayIn {
  end: "source" | "target";
  side: "left" | "right" | "top" | "bottom";
  /** From the line's end, so that it moves with the line. */
  offset: Point;
}

/** About how wide a tag is, in px. */
const widthOf = ({ sig, back }: WayIn) => (sig.length + (back ? back.length + 2 : 0)) * 6.05 + 6;

const endOf = (route: LineRoute, end: "source" | "target"): Point =>
  end === "source" ? route.from : route.curves[route.curves.length - 1].to;

const AWAY = { left: [-50, 0], right: [50, 0], top: [0, -50], bottom: [0, 50] } as const;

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

  /** E: each line's tags. Those at one side of a card are kept apart. */
  readonly #tags = $derived.by(() => {
    const tags = new Map<string, Tag[]>();
    const picture = this.#picture;
    if (params.variant !== "E" || !picture) return tags;
    const lines = new Map(picture.lines.map((l) => [l.id, l]));
    for (const [system, ways] of this.#ways.cards) {
      const id = String(system);
      const card = picture.cards[id];
      const sides = new Map<Tag["side"], { tag: Tag; at: number }[]>();
      for (const way of ways) {
        const line = lines.get(way.line)!;
        const end = line.target === id ? "target" : "source";
        const p = endOf(line.route, end);
        const side = p.x < card.x ? "left" : p.x > card.x + CARD.width ? "right" : p.y < card.y ? "top" : "bottom";
        const at = side === "left" || side === "right" ? p.y : p.x;
        sides.set(side, [...(sides.get(side) ?? []), { tag: { ...way, end, side, offset: { x: 0, y: 0 } }, at }]);
      }
      for (const [side, here] of sides) {
        const level = side === "left" || side === "right";
        here.sort((a, b) => a.at - b.at);
        const to: number[] = [];
        here.forEach(({ tag, at }, i) => {
          const room = level || i === 0 ? 13 : (widthOf(tag) + widthOf(here[i - 1].tag)) / 2 + 2;
          to.push(i === 0 ? at : Math.max(at, to[i - 1] + room));
        });
        const off = to.reduce((sum, t, i) => sum + t - here[i].at, 0) / here.length;
        here.forEach(({ tag, at }, i) => {
          tag.offset[level ? "y" : "x"] = to[i] - off - at;
          tags.set(tag.line, [...(tags.get(tag.line) ?? []), tag]);
        });
      }
    }
    return tags;
  });

  tags(line: string): readonly Tag[] {
    return this.#tags.get(line) ?? [];
  }

  spotOf(tag: Tag, route: LineRoute): LabelSpot {
    const p = endOf(route, tag.end);
    return { x: p.x + tag.offset.x, y: p.y + tag.offset.y, shift: AWAY[tag.side] };
  }

  /** E: a label next to a card at the left or right makes room for the tag there. */
  behind(spot: LabelSpot | null, route: LineRoute, tags: readonly Tag[]): LabelSpot | null {
    const tag = tags.find((t) => spot !== null && spot.shift[0] === AWAY[t.side][0] && spot.shift[0] !== 0);
    if (!tag || spot === null) return spot;
    const points = pointsOn(route, 64);
    if (tag.end === "target") points.reverse();
    const reach = widthOf(tag) + 8;
    const at = points.find((p) => Math.abs(p.x - points[0].x) >= reach);
    return at ? { ...at, shift: spot.shift } : spot;
  }

  on(line: string) {
    return params.variant === "D" ? (this.#ways.lines.get(line) ?? null) : null;
  }
}

export const signatures = new Signatures();
