import { expect, test, vi } from "vitest";
import type { MapView } from "./bindings";
import { mapOf } from "./web/bench/handMade";
import { web, type Picture, type WebMap } from "./web/web";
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
        const { previous, map, ...occasion } = orders.at(-1)!;
        say({ picture: web(previous, map, occasion) });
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
  /** What came of each tidy up. */
  const tidyUps: (Picture | null)[] = [];
  const web = new WebDrawing(mapId, {
    pictures,
    start,
    onError: (e) => errors.push((e as Error).message),
    onTidyUp: (before) => tidyUps.push(before),
  });
  const drawn = {
    /** The map view's contents only go along, so any will do. */
    draw: (map: WebMap, labelWidths: Order["labelWidths"], of = contents()) => web.draw(map, labelWidths, of),
    stop: () => web.stop(),
    tidyUp: () => web.tidyUp(),
    undoTidyUp: (before: Picture) => web.undoTidyUp(before),
    get tidying() { return web.tidying; },
    get picture() { return web.picture; },
    get map() { return web.map; },
    get failed() { return web.failed; },
    get message() { return web.message; },
  };
  return { drawn, started, errors, tidyUps, cards: () => (drawn.picture ? Object.keys(drawn.picture.cards) : null) };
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

/** A square whose corners came one by one, so that drawn from scratch it looks
 * different, and one more system on it. */
const SQUARE: WebMap = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [3, 4], [1, 4]], { homes: [1] });
const LARGER: WebMap = mapOf([1, 2, 3, 4, 5], [[1, 2], [2, 3], [3, 4], [1, 4], [4, 5]], { homes: [1] });
const LARGEST: WebMap = mapOf([1, 2, 3, 4, 5, 6], [[1, 2], [2, 3], [3, 4], [1, 4], [4, 5], [2, 6]], { homes: [1] });

/** A drawing that shows `SQUARE`, which can be tidied up. */
function untidy() {
  const all = drawing();
  for (const map of [ONE, TWO, THREE, SQUARE]) {
    all.drawn.draw(map, { c1: 20 });
    all.started[0].answer();
  }
  all.started[0].orders.length = 0;
  return { ...all, before: all.drawn.picture! };
}

test("a tidy up draws the map anew from the picture there is, and hands that over for its undo (#688 D51)", () => {
  const { drawn, started, tidyUps, before } = untidy();
  drawn.tidyUp();
  expect(started[0].orders).toEqual([{ previous: before, map: SQUARE, labelWidths: { c1: 20 }, tidyUp: true }]);
  expect(drawn.tidying).toBe(true);
  expect(drawn.picture).toBe(before);
  // Once at a time.
  drawn.tidyUp();
  started[0].answer();
  expect(started[0].orders).toHaveLength(1);
  expect(drawn.tidying).toBe(false);
  expect(drawn.picture!.cards).not.toEqual(before.cards);
  expect(tidyUps).toEqual([before]);
});

test("a tidy up that finds nothing better leaves the picture, and says so (#688 D47)", () => {
  const { drawn, started, tidyUps } = drawing();
  // There is no picture to tidy up yet.
  drawn.tidyUp();
  drawn.draw(ONE, {});
  drawn.tidyUp();
  expect(started[0].orders).toHaveLength(1);
  started[0].answer();
  const { cards } = drawn.picture!;
  drawn.tidyUp();
  started[0].answer();
  expect(drawn.picture!.cards).toEqual(cards);
  expect(drawn.tidying).toBe(false);
  expect(tidyUps).toEqual([null]);
});

test("a change during a tidy up starts it over with the newest map, once at most, and shows with it (#688 D49)", () => {
  const { drawn, started, tidyUps, before, cards } = untidy();
  drawn.tidyUp();
  // A name or a mass alone is no change.
  drawn.draw(structuredClone(SQUARE), { c1: 80 });
  expect(started).toHaveLength(1);

  const larger = contents();
  drawn.draw(LARGER, { c5: 30 }, larger);
  expect(started[0].stopped).toBe(true);
  expect(started[1].orders).toEqual([{ previous: before, map: LARGER, labelWidths: { c5: 30 }, tidyUp: true }]);
  // An answer that was on its way is out of date.
  started[0].answer();
  expect(drawn.picture).toBe(before);

  drawn.draw(LARGEST, { c6: 40 });
  expect(started).toHaveLength(2);
  expect(started[1].orders).toHaveLength(1);
  expect(drawn.tidying).toBe(true);
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(drawn.map).toBe(larger);
  expect(drawn.picture!.tidiedUp).toBe(true);
  expect(tidyUps).toEqual([before]);
  expect(drawn.tidying).toBe(false);

  // What came later is an ordinary update.
  expect(started[1].orders.slice(1)).toEqual([{ previous: drawn.picture, map: LARGEST, labelWidths: { c6: 40 } }]);
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5", "6"]);
  expect(tidyUps).toHaveLength(1);
});

test("a tidy up during a calculation waits for it, and takes in what has changed since", () => {
  const { drawn, started, tidyUps, cards } = untidy();
  drawn.draw(LARGER, {});
  drawn.tidyUp();
  expect(drawn.tidying).toBe(true);
  drawn.draw(LARGEST, { c6: 40 });
  expect(started[0].orders).toHaveLength(1);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(tidyUps).toEqual([]);
  const between = drawn.picture;
  expect(started[0].orders.slice(1)).toEqual([
    { previous: between, map: LARGEST, labelWidths: { c6: 40 }, tidyUp: true },
  ]);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5", "6"]);
  expect(tidyUps).toEqual([between]);
  expect(started[0].orders).toHaveLength(2);
});

test("a map left during a tidy up drops it (#688 D49)", () => {
  const { drawn, started, tidyUps, before } = untidy();
  drawn.tidyUp();
  drawn.stop();
  started[0].answer();
  expect(started[0].stopped).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(tidyUps).toEqual([]);
  drawn.draw(SQUARE, {});
  expect(drawn.picture).toBe(before);
  expect(started).toHaveLength(1);
});

test("a tidy up says so once it has taken 0.4 s, however often it starts over (#688 D49)", () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = untidy();
    drawn.tidyUp();
    vi.advanceTimersByTime(300);
    drawn.draw(LARGER, {});
    vi.advanceTimersByTime(99);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1);
    expect(drawn.message).toBe("Tidying up the map…");
    drawn.draw(LARGEST, {});
    started[1].answer();
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(400);
    expect(drawn.message).toBe("Arranging the map…");

    // Pressed while another message shows, it takes over at once.
    drawn.tidyUp();
    expect(drawn.message).toBe("Tidying up the map…");
    started[1].answer();
    expect(drawn.message).toBe("Tidying up the map…");
    started[1].answer();
    expect(drawn.message).toBeNull();

    // Otherwise its time counts from when the button was pressed.
    drawn.draw(SQUARE, {});
    vi.advanceTimersByTime(300);
    drawn.tidyUp();
    vi.advanceTimersByTime(200);
    started[1].answer();
    vi.advanceTimersByTime(199);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1);
    expect(drawn.message).toBe("Tidying up the map…");
  } finally {
    vi.useRealTimers();
  }
});

/** A drawing whose map was tidied up, and then got one more system. */
function tidiedAndChanged() {
  const all = untidy();
  all.drawn.tidyUp();
  all.started[0].answer();
  all.drawn.draw(LARGER, {});
  all.started[0].answer();
  all.started[0].orders.length = 0;
  return all;
}

const placesOf = (picture: Picture | null, cards: string[]) => cards.map((id) => picture!.cards[id]);
const CORNERS = ["1", "2", "3", "4"];

test("undoing a tidy up brings back the whole old picture, with what has changed since (#688 D52)", () => {
  const { drawn, started, before, cards } = tidiedAndChanged();
  const tidied = drawn.picture;
  drawn.undoTidyUp(before);
  expect(started[0].orders).toEqual([{ previous: tidied, map: LARGER, labelWidths: {}, undoTidyUp: before }]);
  expect(drawn.tidying).toBe(false);
  // A change meanwhile is an ordinary one.
  drawn.draw(LARGEST, {});
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
  expect(started[0].orders.slice(1)).toEqual([{ previous: drawn.picture, map: LARGEST, labelWidths: {} }]);
  started[0].answer();
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
});

test("the undo of a tidy up waits for nothing, as it replaces the whole picture", () => {
  const { drawn, started, tidyUps, before } = tidiedAndChanged();
  const tidied = drawn.picture;
  drawn.draw(LARGEST, {});
  drawn.tidyUp();
  drawn.undoTidyUp(before);
  expect(started[0].stopped).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(started[1].orders).toEqual([{ previous: tidied, map: LARGEST, labelWidths: {}, undoTidyUp: before }]);
  started[1].answer();
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
  expect(started[1].orders).toHaveLength(1);
  expect(tidyUps).toHaveLength(1);
});

test("a map left before its tidy up was undone comes back with the old picture", () => {
  const pictures = new WebPictures();
  const { drawn, started } = drawing(pictures);
  for (const map of [ONE, TWO, THREE, SQUARE]) {
    drawn.draw(map, {});
    started[0].answer();
  }
  const before = drawn.picture!;
  drawn.tidyUp();
  started[0].answer();
  drawn.undoTidyUp(before);
  drawn.stop();
  // Here, or when the map next shows.
  const later = drawing(pictures);
  later.drawn.draw(SQUARE, {});
  later.started[0].answer();
  drawn.draw(SQUARE, {});
  started[1].answer();
  for (const { picture } of [later.drawn, drawn]) expect(picture!.cards).toEqual(before.cards);
});

test("a tidy up or its undo that fails leaves the picture, and what has changed is drawn (#688 D28)", () => {
  const { drawn, started, errors, tidyUps, before, cards } = untidy();
  drawn.tidyUp();
  started[0].fail("no room");
  expect(errors).toEqual(["The map can't be tidied up: no room"]);
  expect(drawn.tidying).toBe(false);
  expect(drawn.picture).toBe(before);
  expect(started[0].orders).toHaveLength(1);

  drawn.tidyUp();
  drawn.draw(LARGER, {});
  started[1].breakDown();
  expect(started[2].orders).toEqual([{ previous: before, map: LARGER, labelWidths: {} }]);
  started[2].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(tidyUps).toEqual([]);

  drawn.undoTidyUp(before);
  const picture = drawn.picture;
  started[2].fail("no room");
  expect(errors.slice(2)).toEqual(["The tidy up can't be undone: no room"]);
  expect(drawn.picture).toBe(picture);
  expect(drawn.failed).toBe(false);
});

test("a tidy up that waits is dropped if the map then can't be drawn", () => {
  const { drawn, started, errors } = untidy();
  drawn.draw(LARGER, {});
  drawn.tidyUp();
  started[0].fail("no room");
  expect(errors).toHaveLength(1);
  expect(drawn.failed).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(started[0].orders).toHaveLength(1);
});
