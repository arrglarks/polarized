import { expect, test, vi } from "vitest";
import type { MapView } from "./bindings";
import { mapOf } from "./web/bench/handMade";
import { web, type WebMap } from "./web/web";
import { WebDrawing, WebPictures, type Answer, type Order } from "./webDrawing.svelte";
import type { MapAndFolds } from "./webMap";

/** Workers that answer only when the test says so, by the web's own function. */
function workers() {
  const started: { orders: Order[]; stopped: boolean; answer(): void; fail(message: string): void; breakDown(): void }[] = [];
  const start = () => {
    const orders: Order[] = [];
    const say = (data: Answer) => worker.onmessage?.({ data } as MessageEvent<Answer>);
    const worker = {
      onmessage: null as ((e: MessageEvent<Answer>) => void) | null,
      onerror: null as ((e: ErrorEvent) => void) | null,
      postMessage: (order: Order) => void orders.push(structuredClone(order)),
      terminate: () => void (one.stopped = true),
    };
    const one = {
      orders,
      stopped: false,
      answer: () => {
        const { previous, map, labelWidths } = orders.at(-1)!;
        say({ picture: web(previous, map, { labelWidths }) });
      },
      fail: (error: string) => say({ error }),
      // As browsers tell of a script that didn't load: with no message.
      breakDown: () => worker.onerror?.({ message: undefined } as unknown as ErrorEvent),
    };
    started.push(one);
    return worker;
  };
  return { started, start };
}

const ONE: WebMap = mapOf([1, 2], [[1, 2]], { homes: [1] });
const TWO: WebMap = mapOf([1, 2, 3], [[1, 2], [2, 3]], { homes: [1] });
const THREE: WebMap = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [3, 4]], { homes: [1] });

function drawing(pictures = new WebPictures(), mapId = "a") {
  const { started, start } = workers();
  const errors: string[] = [];
  const web = new WebDrawing(mapId, { pictures, start, onError: (e) => errors.push((e as Error).message) });
  const drawn = {
    /** The map view's contents only go along, so any will do. */
    draw: (map: WebMap, labelWidths: Order["labelWidths"], of = contents()) => web.draw(map, labelWidths, of),
    stop: () => web.stop(),
    get picture() { return web.picture; },
    get map() { return web.map; },
    get failed() { return web.failed; },
    get message() { return web.message; },
  };
  return { drawn, started, errors, cards: () => (drawn.picture ? Object.keys(drawn.picture.cards) : null) };
}

const contents = (): MapAndFolds => ({ view: {} as MapView, unfolded: new Set() });

test("a map is worked out in the worker, each update going on from the picture before", () => {
  const { drawn, started, cards } = drawing();
  expect(drawn.picture).toBeNull();
  drawn.draw(ONE, { c1: 20 });
  expect(started).toHaveLength(1);
  expect(started[0].orders).toEqual([{ previous: null, map: ONE, labelWidths: { c1: 20 } }]);
  expect(drawn.picture).toBeNull();
  started[0].answer();
  expect(cards()).toEqual(["1", "2"]);

  const first = drawn.picture;
  drawn.draw(TWO, {});
  expect(drawn.picture).toBe(first);
  expect(started[0].orders[1].previous).toEqual(first);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
  expect(started).toHaveLength(1);
});

test("a map whose systems and connections haven't changed keeps its picture, whatever its labels say", () => {
  const { drawn, started } = drawing();
  drawn.draw(ONE, {});
  started[0].answer();
  drawn.draw(structuredClone(ONE), { c1: 80 });
  expect(started[0].orders).toHaveLength(1);
});

test("changes during a calculation are worked out once it is done, as one update", () => {
  const { drawn, started, cards } = drawing();
  drawn.draw(ONE, {});
  drawn.draw(TWO, {});
  drawn.draw(THREE, { c3: 30 });
  expect(started[0].orders).toHaveLength(1);
  started[0].answer();
  expect(cards()).toEqual(["1", "2"]);
  expect(started[0].orders.slice(1)).toEqual([{ previous: drawn.picture, map: THREE, labelWidths: { c3: 30 } }]);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4"]);
  expect(started[0].orders).toHaveLength(2);
});

test("an error is told, and the next change of the map tries again", () => {
  const { drawn, started, errors, cards } = drawing();
  drawn.draw(ONE, {});
  started[0].answer();
  drawn.draw(TWO, {});
  started[0].fail("no room");
  expect(errors).toEqual(["The web can't be drawn, so the map shows as a tree: no room"]);
  expect(drawn.failed).toBe(true);
  // A push that changes nothing would only fail again.
  drawn.draw(structuredClone(TWO), {});
  expect(started[0].orders).toHaveLength(2);

  // Told once, until it works again.
  drawn.draw(THREE, {});
  started[0].fail("no room");
  expect(errors).toHaveLength(1);
  drawn.draw(mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [1, 4]], { homes: [1] }), {});
  expect(drawn.failed).toBe(true);
  started[0].answer();
  expect(drawn.failed).toBe(false);
  expect(cards()).toEqual(["1", "2", "3", "4"]);
  expect(errors).toHaveLength(1);
});

test("a worker that breaks down is told of too, and replaced", () => {
  const { drawn, started, errors, cards } = drawing();
  drawn.draw(ONE, {});
  started[0].breakDown();
  expect(errors).toEqual(["The web can't be drawn, so the map shows as a tree: its worker didn't start"]);
  expect(started[0].stopped).toBe(true);
  drawn.draw(TWO, {});
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
  expect(drawn.failed).toBe(false);
});

test("a picture comes with the map it is of, also when that has changed since (#688 D28)", () => {
  const { drawn, started } = drawing();
  const [one, two, three] = [contents(), contents(), contents()];
  drawn.draw(ONE, {}, one);
  expect(drawn.map).toBeNull();
  started[0].answer();
  expect(drawn.map).toBe(one);
  drawn.draw(TWO, {}, two);
  drawn.draw(THREE, {}, three);
  expect(drawn.map).toBe(one);
  started[0].answer();
  expect(drawn.map).toBe(two);
  started[0].answer();
  expect(drawn.map).toBe(three);
});

test("a change taken back during a calculation leaves nothing to work out after it", () => {
  const { drawn, started } = drawing();
  drawn.draw(ONE, {});
  drawn.draw(TWO, {});
  drawn.draw(ONE, {});
  started[0].answer();
  expect(started[0].orders).toHaveLength(1);
});

test("a map left meanwhile drops its calculation, and shows once its picture is up to date (#688 D33)", () => {
  const pictures = new WebPictures();
  const before = drawing(pictures);
  before.drawn.draw(ONE, {});
  before.started[0].answer();
  const picture = before.drawn.picture;
  before.drawn.draw(TWO, {});
  before.drawn.draw(THREE, {});
  before.drawn.stop();
  expect(before.started[0].stopped).toBe(true);

  // An answer that was on its way already shows nowhere.
  before.started[0].answer();
  expect(before.started[0].orders).toHaveLength(2);
  expect(before.cards()).toBeNull();
  const other = drawing(pictures, "b");
  other.drawn.draw(TWO, {});
  expect(other.cards()).toBeNull();
  expect(other.started[0].orders[0].previous).toBeNull();

  // What was missed is one update of the picture it had.
  const after = drawing(pictures);
  after.drawn.draw(THREE, {});
  expect(after.cards()).toBeNull();
  expect(after.started[0].orders).toEqual([{ previous: picture, map: THREE, labelWidths: {} }]);
  after.started[0].answer();
  expect(after.cards()).toEqual(["1", "2", "3", "4"]);

  // With nothing missed there is nothing to work out.
  const again = drawing(pictures);
  again.drawn.draw(THREE, {});
  expect(again.drawn.picture).toEqual(after.drawn.picture);
  expect(again.started).toHaveLength(0);
});

test("one that has stopped goes on with the next map it is given", () => {
  const { drawn, started, cards } = drawing();
  drawn.draw(ONE, {});
  started[0].answer();
  drawn.stop();
  expect(cards()).toBeNull();
  drawn.draw(TWO, {});
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
});

test("a message shows once a calculation has taken 0.4 s, and goes when the picture is ready (#688 D29)", () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = drawing();
    drawn.draw(ONE, {});
    vi.advanceTimersByTime(399);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1);
    expect(drawn.message).toBe("Drawing the map…");
    started[0].answer();
    expect(drawn.message).toBeNull();

    drawn.draw(TWO, {});
    vi.advanceTimersByTime(300);
    // It waits, and the time counts from when it is worked on.
    drawn.draw(THREE, {});
    started[0].answer();
    vi.advanceTimersByTime(300);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(100);
    expect(drawn.message).toBe("Arranging the map…");
    drawn.stop();
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1000);
    expect(drawn.message).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});

test("a map with nothing on it yet, or shown as a tree, is drawn, not arranged", () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = drawing();
    drawn.draw(mapOf([], [], { homes: [] }), {});
    started[0].answer();
    drawn.draw(ONE, {});
    vi.advanceTimersByTime(400);
    expect(drawn.message).toBe("Drawing the map…");
    started[0].fail("no room");
    expect(drawn.message).toBeNull();
    expect(drawn.picture).toBeNull();
    drawn.draw(TWO, {});
    vi.advanceTimersByTime(400);
    expect(drawn.message).toBe("Drawing the map…");
  } finally {
    vi.useRealTimers();
  }
});
