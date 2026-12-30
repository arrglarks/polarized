import { expect, test } from "vitest";
import { mapOf } from "./web/bench/handMade";
import { web, type WebMap } from "./web/web";
import { WebDrawing, WebPictures, type Answer, type Order } from "./webDrawing.svelte";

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
  const drawn = new WebDrawing(mapId, { pictures, start, onError: (e) => errors.push((e as Error).message) });
  return { drawn, started, errors, cards: () => Object.keys(drawn.picture?.cards ?? {}) };
}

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

test("each map keeps its picture for when it shows again, and one left meanwhile is dropped", () => {
  const pictures = new WebPictures();
  const before = drawing(pictures);
  before.drawn.draw(ONE, {});
  before.started[0].answer();
  before.drawn.draw(TWO, {});
  before.drawn.stop();
  expect(before.started[0].stopped).toBe(true);

  expect(drawing(pictures, "b").drawn.picture).toBeNull();
  const after = drawing(pictures);
  expect(after.drawn.picture).toEqual(before.drawn.picture);
  after.drawn.draw(ONE, {});
  expect(after.started).toHaveLength(0);
  after.drawn.draw(TWO, {});
  expect(after.started[0].orders[0].previous).toEqual(before.drawn.picture);
});
