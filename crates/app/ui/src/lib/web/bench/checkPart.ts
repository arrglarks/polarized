/** Checks the web on the test maps and the random maps, a part of them per test file (#717). */
import { beforeAll, describe, expect, test } from "vitest";
import { unknownCardId } from "../../picture";
import { web, type Picture, type WebMap } from "../web";
import { signaturesIntoOf, writtenOn } from "./labels";
import { RANDOM_MAPS, SLOW, TEST_MAPS } from "./maps";
import { beginningOf, play } from "./model";
import { broken, brokenBy, brokenByTidyUp, drawingOf, drawnOf, inAnotherOrder, movedBy, webMapOf } from "./rules";
import { distanceTo, meet, score } from "./score";
import { withTidyUp } from "./tidyUps";

/**
 * How many test files share the maps: `parts/1.test.ts` and so on. Vitest runs
 * files side by side, but the tests of one file one after another. CI plays all
 * random maps in two jobs per system, each with half of the files, on machines
 * with three or four cores. 8 files keep either busy to the end.
 */
export const PARTS = 16;

const MAPS = [...TEST_MAPS, ...RANDOM_MAPS].map(withTidyUp).map((m, i) => ({ ...m, name: `${i + 1}: ${m.name}` }));

/**
 * The maps of one part, from 1. They are dealt out forth and back, as the large
 * ones come last and every other random map has hubs, and both take longest.
 */
function mapsOf(part: number) {
  return MAPS.filter((_, i) => {
    const at = i % PARTS;
    return part === 1 + (Math.floor(i / PARTS) % 2 === 0 ? at : PARTS - 1 - at);
  });
}

/** Plays every step of the maps of one part, and checks each picture against the rules of #688. */
export function checkPart(part: number): void {
  describe.each(mapsOf(part))("map $name", { timeout: SLOW }, (testMap) => {
    const maps = play(testMap).map(webMapOf);
    const names = ["the first drawing", ...testMap.steps.map((s) => s.name)];
    /** Which map and picture each step went on from: the ones before it, or before the tidy up that it undoes. */
    const from = [0, ...testMap.steps.map(({ undoTidyUp = 1 }, i) => i + 1 - undoTidyUp)];
    /** The picture of `map`, which is that of step `i`, after the pictures `soFar`. */
    const next = (soFar: readonly Picture[], map: WebMap, i: number) => web(soFar.at(-1) ?? null, map, {
      ...writtenOn(map),
      tidyUp: testMap.steps[i - 1]?.tidyUp,
      ...(from[i] < i - 1 && { undoTidyUp: soFar[from[i]] }),
    });
    const pictures: Picture[] = [];
    beforeAll(() => {
      maps.forEach((map, i) => pictures.push(next(pictures, map, i)));
    }, SLOW);

    test("the first drawing keeps R7 and D8", () => {
      expect(broken(drawingOf(maps[0], pictures[0]))).toEqual([]);
    });

    test("every update keeps R1 to R4, R7 and D8", () => {
      const found = testMap.steps.flatMap(({ sameAs, tidyUp }, k) => {
        const [i, was] = [k + 1, from[k + 1]];
        const update = { was: maps[was], previous: pictures[was], map: maps[i], picture: pictures[i] };
        if (tidyUp) return brokenByTidyUp(update).map((what) => `${names[i]}: ${what}`);
        const earlier = new Set(maps.slice(0, was + 1).flatMap((map) => map.connections.map((c) => c.id)));
        return brokenBy({ ...update, earlier, isBack: sameAs !== undefined }).map((what) => `${names[i]}: ${what}`);
      });
      expect(found).toEqual([]);
    });

    test("hubs stay folded or unfolded in a tidy up, and no place from before is remembered (D46, D48)", () => {
      const i = testMap.steps.findIndex((s) => s.tidyUp) + 1;
      expect(i).toBeGreaterThan(0);
      const cards = (p: Picture) => Object.keys(p.cards).sort();
      expect(cards(pictures[i])).toEqual(cards(pictures[i - 1]));
      if (pictures[i].tidiedUp) expect(pictures[i]).toMatchObject({ gone: { cards: {} }, unfolded: [] });
    });

    test("no line as drawn passes behind a card, nor runs on top of another (D18, D19)", () => {
      const found = maps.flatMap((map, i) => {
        const { behind, hidden } = score(drawnOf(map, pictures[i]));
        return behind + hidden === 0 ? [] : [`${names[i]}: ${behind} behind cards, ${hidden} hidden`];
      });
      expect(found).toEqual([]);
    });

    test("the labels of connections between the same two systems are each on their own line (D19)", () => {
      const found = maps.flatMap((map, i) => {
        const { lines } = drawnOf(map, pictures[i]);
        const spots = new Map(pictures[i].lines.map((l) => [l.id, l.label]));
        const twins = lines.filter((l) => lines.some((o) => o !== l && o.source === l.source && o.target === l.target));
        return twins.filter((l) => distanceTo(spots.get(l.id)!, l.points) > 0.5).map((l) => `${names[i]}: ${l.id}`);
      });
      expect(found).toEqual([]);
    });

    test("when only signatures change, no card or line moves, nor any label that none of them covers (#806)", () => {
      const ways = (p: Picture) => ({ cards: p.cards, routes: p.lines.map((l) => [l.id, l.route]) });
      maps.forEach((map, i) => {
        // The map's own change as well, and go to the other end.
        const connections = map.connections.map((c) => ({ ...c, a_wormhole: c.b_wormhole, b_wormhole: c.a_wormhole }));
        const written = writtenOn(map);
        for (const signatures of [{}, signaturesIntoOf(map, "others")]) {
          const picture = web(pictures[i], { ...map, connections }, { ...written, signatures });
          expect(ways(picture), names[i]).toEqual(ways(pictures[i]));
          const drawn = drawnOf(map, pictures[i], written);
          const { signatures: now } = drawnOf(map, picture, { signatures });
          const before = new Map(pictures[i].lines.map((l) => [l.id, l.label]));
          const moved = picture.lines.filter((l) => l.label?.x !== before.get(l.id)?.x || l.label?.y !== before.get(l.id)?.y);
          const unasked = moved.filter((l) => {
            const label = drawn.labels.find((o) => o.line === l.id);
            return label && !now.some((s) => meet(s.box, label.box, 0));
          });
          expect(unasked.map((l) => l.id), names[i]).toEqual([]);
        }
      });
    });

    test("every picture comes out the same whatever order the map is listed in (R5)", () => {
      const others: Picture[] = [];
      maps.forEach((map, i) => {
        others.push(next(others, inAnotherOrder(map), i));
        expect(others[i], names[i]).toEqual(pictures[i]);
      });
    });

    test("takes at most 250,000 tries for a first drawing or a tidy up, and 150,000 for an update (D3)", () => {
      expect(pictures[0].tries).toBeGreaterThan(0);
      expect(pictures[0].tries).toBeLessThanOrEqual(250_000);
      testMap.steps.forEach(({ tidyUp }, i) =>
        expect(pictures[i + 1].tries, names[i + 1]).toBeLessThanOrEqual(tidyUp ? 250_000 : 150_000));
    });

    test("the whole map arriving at once on its first few systems keeps the rules while it is shown", () => {
      const was = webMapOf(beginningOf(testMap.start, 4));
      const previous = web(null, was);
      const picture = web(previous, maps[0]);
      expect(brokenBy({ was, previous, map: maps[0], picture, earlier: new Set() })).toEqual([]);
      expect(web(previous, inAnotherOrder(maps[0]))).toEqual(picture);
      expect(picture.tries).toBeLessThanOrEqual(150_000);
    });

    test("the leftmost system cut off from its chain is no row for the next single system (D9, D12)", () => {
      // As far left as every chain that is drawn from scratch.
      const { cards } = pictures[0];
      const [left] = maps[0].systems.map((s) => String(s.id)).filter((id) => id in cards && !maps[0].homes.includes(Number(id)))
        .sort((p, q) => cards[p].x - cards[q].x);
      const previous: Picture = {
        ...pictures[0],
        cards: Object.fromEntries(Object.entries(cards).map(([id, p]) => [id, { x: p.x - cards[left].x, y: p.y }])),
      };
      const isLeft = (id: number) => String(id) === left;
      const cut: WebMap = {
        ...maps[0],
        connections: maps[0].connections.filter((c) => !isLeft(c.a) && !isLeft(c.b)),
        unknowns: maps[0].unknowns.filter((u) => !isLeft(u.system)),
        dead_ends: maps[0].dead_ends.filter((d) => !isLeft(d.hub)),
      };
      const alone = web(previous, cut);
      expect(alone.cards[left]).toEqual(previous.cards[left]);
      const map = { ...cut, systems: [...cut.systems, { id: 99_999 }] };
      const picture = web(alone, map);
      expect(picture.cards).toHaveProperty("99999");
      expect(brokenBy({ was: cut, previous: alone, map, picture, earlier: new Set() })).toEqual([]);
    });

    test("an undone removal, a hub folded again and a character leaving a dead end bring the old picture back (D6, D15, D16)", () => {
      const back = testMap.steps.flatMap(({ name, sameAs }, i) => (sameAs === undefined ? [] : [{ name, at: i + 1, sameAs }]));
      expect(back).not.toEqual([]);
      for (const { name, at, sameAs } of back) expect(pictures[at].cards, name).toEqual(pictures[at - sameAs].cards);
    });

    test("a card that folding a hub moves goes back to where it was before (D15)", () => {
      maps.forEach((map, i) => {
        if (!maps[from[i]].unfolded.some((hub) => !map.unfolded.includes(hub))) return;
        for (const id of movedBy({ previous: pictures[from[i]], picture: pictures[i] }).moved) {
          // Or its unknown system was, if it was one (D4).
          const was = map.connections.filter((c) => String(c.b) === id && c.a_wormhole.sig_id !== null)
            .map((c) => unknownCardId({ system: c.a, sig_id: c.a_wormhole.sig_id! }));
          const places = pictures.slice(0, from[i]).flatMap((p) => [id, ...was].map((card) => p.cards[card]));
          expect(places, `${names[i]}: ${id}`).toContainEqual(pictures[i].cards[id]);
        }
      });
    });
  });
}
