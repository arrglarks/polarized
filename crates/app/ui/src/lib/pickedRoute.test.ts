import { describe, expect, test } from "vitest";
import type { Destination, Destinations, FullRoute, RouteCounts, RouteSystem } from "./bindings";
import { PickedRoute } from "./pickedRoute.svelte";

const JITA = 30000142;
const PERIMETER = 30000144;
const J105443 = 31000007;
const AMARR = 30002187;

const route = (...systems: number[]): FullRoute => ({
  systems: systems.map((system_id) => ({ system_id }) as RouteSystem),
  notes: [],
});
const counts = (route: FullRoute | null) =>
  route && ({ jumps: route.systems.length - 1 } as RouteCounts);

const MAIN = route(JITA, PERIMETER, AMARR);
const DOUBTFUL = route(JITA, AMARR);

/** The pick on a list of Amarr and Perimeter. Rust says what is picked with
 * the next `push`, as a test tells it to. */
function setUp() {
  let topic = topicOf(null);
  const seen = { picks: [] as (number | null)[], errors: [] as unknown[] };
  const rust = { pick: async (_system: number | null): Promise<unknown> => null };
  const picked = new PickedRoute({
    topic: () => topic,
    pick: (system) => {
      seen.picks.push(system);
      return rust.pick(system);
    },
    onError: (e) => seen.errors.push(e),
  });
  const push = (
    system: number | null,
    main: FullRoute | null = MAIN,
    doubtful: FullRoute | null = DOUBTFUL,
  ) => {
    topic = topicOf(system, main, doubtful);
  };
  return { picked, seen, rust, push };
}

function topicOf(
  system_id: number | null,
  main: FullRoute | null = null,
  doubtful: FullRoute | null = null,
): Destinations {
  const line = (id: number) =>
    ({ system_id: id, main: counts(main), doubtful: counts(doubtful) }) as Destination;
  return {
    list: [line(PERIMETER), line(AMARR)],
    picked: system_id === null ? null : { system_id, main, doubtful },
  } as Destinations;
}

describe("the picked route", () => {
  test("nothing is shown until Rust says that something is picked", async () => {
    const { picked, seen, push } = setUp();
    await picked.press(AMARR);
    expect(seen.picks).toEqual([AMARR]);
    expect([picked.line, picked.shown]).toEqual([null, null]);
    push(AMARR);
    expect(picked.line?.system_id).toBe(AMARR);
    expect(picked.shown).toBe(MAIN);
  });

  test("a press on the picked line ends the pick, and one on another moves it", async () => {
    const { picked, seen, push } = setUp();
    push(AMARR);
    await picked.press(PERIMETER);
    push(PERIMETER);
    await picked.press(PERIMETER);
    expect(seen.picks).toEqual([PERIMETER, null]);
  });

  test("it switches to the doubtful route and back", () => {
    const { picked, push } = setUp();
    push(AMARR);
    expect(picked.other).toEqual({ counts: counts(DOUBTFUL), doubtful: true });
    picked.switch();
    expect([picked.shown, picked.doubtful]).toEqual([DOUBTFUL, true]);
    expect(picked.other).toEqual({ counts: counts(MAIN), doubtful: false });
    picked.switch();
    expect([picked.shown, picked.doubtful]).toEqual([MAIN, false]);
  });

  test("the route switched to stays while it changes, and the only one left shows", () => {
    const { picked, push } = setUp();
    push(AMARR);
    picked.switch();
    const shorter = route(PERIMETER, AMARR);
    push(AMARR, MAIN, shorter);
    expect(picked.shown).toBe(shorter);
    push(AMARR, MAIN, null);
    expect([picked.shown, picked.doubtful, picked.other]).toEqual([MAIN, false, null]);
    push(AMARR, null, DOUBTFUL);
    expect([picked.shown, picked.doubtful, picked.other]).toEqual([DOUBTFUL, true, null]);
    push(AMARR, null, null);
    expect([picked.shown, picked.doubtful, picked.other]).toEqual([null, false, null]);
  });

  test("the main route shows first at each pick", async () => {
    const { picked, push } = setUp();
    push(AMARR);
    picked.switch();
    push(PERIMETER);
    expect(picked.shown).toBe(MAIN);
    push(AMARR);
    picked.switch();
    await picked.close();
    push(null);
    expect(picked.shown).toBeNull();
    await picked.press(AMARR);
    push(AMARR);
    expect(picked.shown).toBe(MAIN);
  });

  // Of a destination with one route left Rust shows that too, so what Rust
  // hears doesn't change with it (D9 of #745).
  test("Rust hears the route switched to, until the next pick", async () => {
    const { picked, push } = setUp();
    expect(picked.choice).toBe("Main");
    push(AMARR);
    expect(picked.choice).toBe("Main");
    push(AMARR, null, DOUBTFUL);
    expect([picked.shown, picked.choice]).toEqual([DOUBTFUL, "Main"]);
    push(AMARR);
    picked.switch();
    expect(picked.choice).toBe("Doubtful");
    push(AMARR, MAIN, null);
    expect([picked.shown, picked.choice]).toEqual([MAIN, "Doubtful"]);
    push(PERIMETER);
    expect(picked.choice).toBe("Main");
    push(AMARR);
    await picked.press(PERIMETER);
    expect(picked.choice).toBe("Main");
  });

  test("a refused pick is reported", async () => {
    const { picked, seen, rust } = setUp();
    rust.pick = async () => Promise.reject("gone");
    await picked.press(AMARR);
    expect(seen.errors).toEqual(["gone"]);
  });
});

describe("the system pointed at", () => {
  test("is the hovered one, or else the focused one", () => {
    const { picked, push } = setUp();
    push(AMARR);
    picked.focusOn(JITA);
    expect(picked.pointed?.system_id).toBe(JITA);
    picked.hover(PERIMETER);
    expect(picked.pointed?.system_id).toBe(PERIMETER);
    picked.leave(PERIMETER);
    expect(picked.pointed?.system_id).toBe(JITA);
    picked.blur(JITA);
    expect(picked.pointed).toBeNull();
  });

  test("leaving one system doesn't let go of the next", () => {
    const { picked, push } = setUp();
    push(AMARR);
    picked.hover(JITA);
    picked.hover(PERIMETER);
    picked.leave(JITA);
    expect(picked.pointed?.system_id).toBe(PERIMETER);
  });

  test("is only one on the route shown", () => {
    const { picked, push } = setUp();
    push(AMARR);
    picked.hover(PERIMETER);
    picked.switch();
    expect(picked.pointed).toBeNull();
    picked.hover(J105443);
    expect(picked.pointed).toBeNull();
  });
});
