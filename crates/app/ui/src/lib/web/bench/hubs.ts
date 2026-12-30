/** Adds EVE-Scout hubs to a random map, and steps that unfold and fold them (#688 D13 to D17). */
import { hops, type Change, type Shape, type Step, type TestMap } from "./model";
import { random } from "../search";

/** The dead ends of the two hubs: about as many as Thera and Turnur have. */
const DEAD_ENDS = { least: 4, most: 18 };

/**
 * `map` with two hubs, folded at the start, and steps for them among its own.
 * The same seed gives the same map. The hubs' systems have IDs above all others.
 */
export function withHubs(map: TestMap, seed: number): TestMap {
  const r = random(seed);
  const pick = <T>(from: readonly T[]): T => from[Math.floor(r() * from.length)];
  let id = 1000;
  let link = 0;
  const connection = () => `h${++link}`;

  const start: Shape = structuredClone(map.start);
  const reached = [...hops(start, start.homes).keys()].filter((s) => !start.hubs.includes(s));
  const hubs = [1, 2].map(() => {
    const hub = id++;
    start.systems.push(hub);
    start.hubs.push(hub);
    start.connections.push({ id: connection(), a: pick(reached), b: hub, collapsed: false, imported: false });
    const many = DEAD_ENDS.least + Math.floor(r() * (DEAD_ENDS.most - DEAD_ENDS.least + 1));
    const ends = Array.from({ length: many }, () => {
      const end = id++;
      start.systems.push(end);
      start.connections.push({ id: connection(), a: hub, b: end, collapsed: false, imported: true });
      return end;
    });
    return { hub, ends };
  });

  const [one, two] = hubs;
  const step = (name: string, hub: number, changes: Change[], sameAs?: number): Step =>
    ({ name, follow: hub, changes, ...(sameAs && { sameAs }) });
  const unfold = (...all: typeof hubs): Change[] => all.map(({ hub }) => ({ do: "unfold", hub }));
  const fold = (...all: typeof hubs): Change[] => all.map(({ hub }) => ({ do: "fold", hub }));
  const visited = pick(one.ends);
  const [before, after] = [map.steps.slice(0, 2), map.steps.slice(2)];
  const cut = after.findIndex((s) => s.changes.some((c) => c.do === "undo")) + 1;
  return {
    ...map,
    start,
    steps: [
      step("A hub is unfolded", one.hub, unfold(one)),
      step("It is folded again", one.hub, fold(one), 2),
      step("A character enters a dead end", one.hub, [{ do: "enter", system: visited }]),
      step("They leave it again", one.hub, [{ do: "leave", system: visited }], 2),
      step("One hub is unfolded", one.hub, unfold(one)),
      step("Another hub is unfolded, too", two.hub, unfold(two)),
      step("The first is folded", one.hub, fold(one)),
      step("The second is folded", two.hub, fold(two), 4),
      step("A hub is unfolded, and changes follow", one.hub, unfold(one)),
      ...before,
      step("A character enters one of its dead ends", one.hub, [{ do: "enter", system: visited }]),
      step("EVE-Scout adds a connection to the unfolded hub", one.hub, [
        { do: "add", from: one.hub, system: id++, connection: connection(), imported: true },
      ]),
      step("The hub is folded with a character in a dead end", one.hub, fold(one)),
      step("They leave it", one.hub, [{ do: "leave", system: visited }]),
      step("Both hubs are unfolded at once", two.hub, unfold(one, two)),
      step("The second one is folded", two.hub, fold(two)),
      step("The first one is folded", one.hub, fold(one), 3),
      ...after.slice(0, cut),
      step("Both hubs are unfolded before a sync", two.hub, unfold(two, one)),
      ...after.slice(cut),
      step("Both are folded, as by a restart", two.hub, fold(two, one)),
    ],
  };
}
