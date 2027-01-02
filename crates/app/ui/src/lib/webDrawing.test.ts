import { expect, test, vi } from "vitest";
import type { MapView } from "./bindings";
import { mapOf } from "./web/bench/handMade";
import { web, type Picture, type WebMap } from "./web/web";
import { WebDrawing, type Answer, type Order } from "./webDrawing.svelte";
import type { MapAndFolds } from "./webMap";
import { WebPictures, type PictureFiles } from "./webPictures";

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

/** Pictures in files that are there as long as the test is. */
function files(): PictureFiles {
  const texts = new Map<string, string>();
  return { get: async (id) => texts.get(id) ?? null, save: async (id, text) => void texts.set(id, text) };
}

/** Lets everything run that waits for nothing but its turn. */
async function settled() {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

function drawing(pictures = new WebPictures(files()), mapId = "a") {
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
    draw: async (map: WebMap, labelWidths: Order["labelWidths"], of = contents(), signatures: Order["signatures"] = {}, partsKey = "") => {
      web.draw(map, { labelWidths, signatures, partsKey }, of);
      await settled();
    },
    stop: () => web.stop(),
    tidyUp: () => web.tidyUp(),
    undoTidyUp: (before: Picture) => web.undoTidyUp(before),
    get tidying() { return web.tidying; },
    get canTidyUp() { return web.canTidyUp; },
    get picture() { return web.picture; },
    get map() { return web.map; },
    get drawnAnew() { return web.drawnAnew; },
    get showsTree() { return web.showsTree; },
    get message() { return web.message; },
  };
  return { drawn, started, errors, tidyUps, cards: () => (drawn.picture ? Object.keys(drawn.picture.cards) : null) };
}

const contents = (): MapAndFolds => ({ view: {} as MapView, unfolded: new Set() });

test("a map is worked out in the worker, each update going on from the picture before", async () => {
  const { drawn, started, cards } = drawing();
  expect(drawn.picture).toBeNull();
  await drawn.draw(ONE, { c1: 20 });
  expect(started).toHaveLength(1);
  expect(started[0].orders).toEqual([{ previous: null, map: ONE, labelWidths: { c1: 20 }, signatures: {}, partsKey: "", away: true }]);
  expect(drawn.picture).toBeNull();
  started[0].answer();
  expect(cards()).toEqual(["1", "2"]);

  const first = drawn.picture;
  await drawn.draw(TWO, {});
  expect(drawn.picture).toBe(first);
  expect(started[0].orders[1].previous).toEqual(first);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
  expect(started).toHaveLength(1);
});

test("a map whose systems and connections haven't changed keeps its picture, whatever its labels say", async () => {
  const { drawn, started } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  await drawn.draw(structuredClone(ONE), { c1: 80 });
  expect(started[0].orders).toHaveLength(1);
});

test("a map whose signatures have changed is worked out again, though nothing else has (#806)", async () => {
  const { drawn, started } = drawing();
  const into = (text: string) => ({ "1-2": { 2: { text, title: "ABC-123 in One leads here", width: 9 * text.length } } });
  const shown = () => drawn.picture!.lines[0].signatures?.target?.text;
  await drawn.draw(ONE, {}, contents(), into("ABC"));
  started[0].answer();
  expect(shown()).toBe("ABC");
  // Another signature has been added that starts with the same letters.
  await drawn.draw(ONE, {}, contents(), into("ABC-123"));
  started[0].answer();
  expect(shown()).toBe("ABC-123");
  await drawn.draw(ONE, { c1: 20 }, contents(), into("ABC-123"));
  expect(started[0].orders).toHaveLength(2);
});

test("a map whose lines are to show something else is worked out again, though nothing else has changed (#586)", async () => {
  const pictures = new WebPictures(files());
  const { drawn, started } = drawing(pictures);
  const show = (partsKey: string, to = drawn) => to.draw(ONE, { c1: 20 }, contents(), {}, partsKey);
  await show("all");
  started[0].answer();
  await show("less");
  expect(started[0].orders.map((o) => o.partsKey)).toEqual(["all", "less"]);
  started[0].answer();
  await show("less");
  expect(started[0].orders).toHaveLength(2);

  // Also if it was changed while another map or the tree showed.
  drawn.stop();
  const back = drawing(pictures);
  await show("all", back.drawn);
  expect(back.started[0].orders.map((o) => o.partsKey)).toEqual(["all"]);
});

test("changes during a calculation are worked out once it is done, as one update", async () => {
  const { drawn, started, cards } = drawing();
  await drawn.draw(ONE, {});
  await drawn.draw(TWO, {});
  await drawn.draw(THREE, { c3: 30 });
  expect(started[0].orders).toHaveLength(1);
  started[0].answer();
  expect(cards()).toEqual(["1", "2"]);
  expect(started[0].orders.slice(1)).toEqual([{ previous: drawn.picture, map: THREE, labelWidths: { c3: 30 }, signatures: {}, partsKey: "", away: false }]);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4"]);
  expect(started[0].orders).toHaveLength(2);
});

test("an error is told, and the next change of the map tries again", async () => {
  const { drawn, started, errors, cards } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  await drawn.draw(TWO, {});
  started[0].fail("no room");
  expect(errors).toEqual(["The web can't be drawn, so the map shows as a tree: no room"]);
  expect(drawn.showsTree).toBe(true);
  // A push that changes nothing would only fail again.
  await drawn.draw(structuredClone(TWO), {});
  expect(started[0].orders).toHaveLength(2);

  // Told once, until it works again.
  await drawn.draw(THREE, {});
  started[0].fail("no room");
  expect(errors).toHaveLength(1);
  await drawn.draw(mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [1, 4]], { homes: [1] }), {});
  expect(drawn.showsTree).toBe(true);
  started[0].answer();
  expect(drawn.showsTree).toBe(false);
  expect(cards()).toEqual(["1", "2", "3", "4"]);
  expect(errors).toHaveLength(1);
});

test("a worker that breaks down is told of too, and replaced", async () => {
  const { drawn, started, errors, cards } = drawing();
  await drawn.draw(ONE, {});
  started[0].breakDown();
  expect(errors).toEqual(["The web can't be drawn, so the map shows as a tree: its worker didn't start"]);
  expect(started[0].stopped).toBe(true);
  await drawn.draw(TWO, {});
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
  expect(drawn.showsTree).toBe(false);
});

test("a picture comes with the map it is of, also when that has changed since (#688 D28)", async () => {
  const { drawn, started } = drawing();
  const [one, two, three] = [contents(), contents(), contents()];
  await drawn.draw(ONE, {}, one);
  expect(drawn.map).toBeNull();
  started[0].answer();
  expect(drawn.map).toBe(one);
  await drawn.draw(TWO, {}, two);
  await drawn.draw(THREE, {}, three);
  expect(drawn.map).toBe(one);
  started[0].answer();
  expect(drawn.map).toBe(two);
  started[0].answer();
  expect(drawn.map).toBe(three);
});

test("a change taken back during a calculation leaves nothing to work out after it", async () => {
  const { drawn, started } = drawing();
  await drawn.draw(ONE, {});
  await drawn.draw(TWO, {});
  await drawn.draw(ONE, {});
  started[0].answer();
  expect(started[0].orders).toHaveLength(1);
});

test("a map left meanwhile drops its calculation, and shows once its picture is up to date (#688 D33)", async () => {
  const pictures = new WebPictures(files());
  const before = drawing(pictures);
  await before.drawn.draw(ONE, {});
  before.started[0].answer();
  const picture = before.drawn.picture;
  await before.drawn.draw(TWO, {});
  await before.drawn.draw(THREE, {});
  before.drawn.stop();
  expect(before.started[0].stopped).toBe(true);

  // An answer that was on its way already shows nowhere.
  before.started[0].answer();
  expect(before.started[0].orders).toHaveLength(2);
  expect(before.cards()).toBeNull();
  const other = drawing(pictures, "b");
  await other.drawn.draw(TWO, {});
  expect(other.cards()).toBeNull();
  expect(other.started[0].orders[0].previous).toBeNull();

  // What was missed is one update of the picture it had.
  const after = drawing(pictures);
  await after.drawn.draw(THREE, {});
  expect(after.cards()).toBeNull();
  expect(after.started[0].orders).toEqual([{ previous: picture, map: THREE, labelWidths: {}, signatures: {}, partsKey: "", away: true }]);
  after.started[0].answer();
  expect(after.cards()).toEqual(["1", "2", "3", "4"]);

  // With nothing missed there is nothing to work out.
  const again = drawing(pictures);
  await again.drawn.draw(THREE, {});
  expect(again.drawn.picture).toEqual(after.drawn.picture);
  expect(again.started).toHaveLength(0);
});

test("one that has stopped goes on with the next map it is given", async () => {
  const { drawn, started, cards } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  drawn.stop();
  expect(cards()).toBeNull();
  await drawn.draw(TWO, {});
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
});

test("a map shown as a tree stays one until its web is ready, and picking the tree again drops that (#688 D56)", async () => {
  const { drawn, started, cards } = drawing();
  // Opened as a web, it is never a tree (D29).
  await drawn.draw(ONE, {});
  expect(drawn.showsTree).toBe(false);

  drawn.stop();
  await drawn.draw(ONE, {});
  await drawn.draw(TWO, {});
  expect(drawn.showsTree).toBe(true);
  drawn.stop();
  expect(started[1].stopped).toBe(true);
  started[1].answer();
  expect(cards()).toBeNull();
  expect(drawn.showsTree).toBe(true);

  await drawn.draw(TWO, {});
  started[2].answer();
  expect(cards()).toEqual(["1", "2", "3"]);
  expect(drawn.showsTree).toBe(false);
});

test("back from the tree a web has its picture, with what was missed as one update of it (#688 D57)", async () => {
  const { drawn, started } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  const picture = drawn.picture;
  drawn.stop();
  // Nothing was missed, so there is nothing to work out.
  await drawn.draw(ONE, {});
  expect(drawn.picture).toBe(picture);
  expect(drawn.showsTree).toBe(false);
  expect(started).toHaveLength(1);

  drawn.stop();
  await drawn.draw(THREE, {});
  expect(started[1].orders).toEqual([{ previous: picture, map: THREE, labelWidths: {}, signatures: {}, partsKey: "", away: true }]);
});

test("picking the web again tries a map again that couldn't be drawn, and tells of it again", async () => {
  const { drawn, started, errors } = drawing();
  await drawn.draw(ONE, {});
  started[0].fail("no room");
  drawn.stop();
  await drawn.draw(ONE, {});
  started[1].fail("no room");
  expect(errors).toHaveLength(2);
  expect(drawn.showsTree).toBe(true);
});

test("a message shows once a calculation has taken 0.4 s, and goes when the picture is ready (#688 D29)", async () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = drawing();
    await drawn.draw(ONE, {});
    vi.advanceTimersByTime(399);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1);
    expect(drawn.message).toBe("Drawing the map…");
    started[0].answer();
    expect(drawn.message).toBeNull();

    await drawn.draw(TWO, {});
    vi.advanceTimersByTime(300);
    // It waits, and the time counts from when it is worked on.
    await drawn.draw(THREE, {});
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

test("a map with nothing on it yet, or shown as a tree, is drawn, not arranged", async () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = drawing();
    await drawn.draw(mapOf([], [], { homes: [] }), {});
    started[0].answer();
    await drawn.draw(ONE, {});
    vi.advanceTimersByTime(400);
    expect(drawn.message).toBe("Drawing the map…");
    started[0].fail("no room");
    expect(drawn.message).toBeNull();
    expect(drawn.picture).toBeNull();
    await drawn.draw(TWO, {});
    vi.advanceTimersByTime(400);
    expect(drawn.message).toBe("Drawing the map…");
  } finally {
    vi.useRealTimers();
  }
});

/** `n` systems in a row, connected to a home. */
const rowOf = (n: number): WebMap =>
  mapOf(Array.from({ length: n }, (_, i) => i + 1), Array.from({ length: n - 1 }, (_, i) => [i + 1, i + 2]), { homes: [1] });

test("after a restart a map shows the places it had, once they are up to date (#688 D30, D33)", async () => {
  const disk = files();
  const before = drawing(new WebPictures(disk));
  await before.drawn.draw(rowOf(6), {});
  before.started[0].answer();
  const { cards } = before.drawn.picture!;
  await settled();

  const after = drawing(new WebPictures(disk));
  // What comes while the file is read is one update with what was missed.
  void after.drawn.draw(rowOf(6), {});
  expect(after.started).toHaveLength(0);
  void after.drawn.draw(rowOf(7), {});
  await settled();
  expect(after.drawn.picture).toBeNull();
  expect(after.started[0].orders).toHaveLength(1);
  expect(after.started[0].orders[0]).toMatchObject({ previous: { cards }, map: rowOf(7), away: true });
  after.started[0].answer();
  expect(after.drawn.picture!.cards).toMatchObject(cards);
  expect(Object.keys(after.drawn.picture!.cards)).toHaveLength(7);
  expect(after.drawn.drawnAnew).toBe(false);
});

test("nothing is worked out for a map that is left while its file is read", async () => {
  const { drawn, started } = drawing();
  void drawn.draw(ONE, {});
  drawn.stop();
  await settled();
  expect(started).toHaveLength(0);
  // Unless it shows again.
  await drawn.draw(TWO, {});
  expect(started[0].orders.map((o) => o.map)).toEqual([TWO]);
});

test("a map that is drawn from scratch as it opens says so, until its next picture (#688 D32, D33)", async () => {
  const pictures = new WebPictures(files());
  const first = drawing(pictures);
  await first.drawn.draw(rowOf(4), {});
  first.started[0].answer();
  expect(first.drawn.drawnAnew).toBe(true);
  await first.drawn.draw(rowOf(5), {});
  first.started[0].answer();
  expect(first.drawn.drawnAnew).toBe(false);
  first.drawn.stop();

  // Half of the systems were in the last picture: an update.
  const second = drawing(pictures);
  await second.drawn.draw(rowOf(10), {});
  second.started[0].answer();
  expect(second.drawn.drawnAnew).toBe(false);
  second.drawn.stop();

  // Fewer: from scratch.
  const third = drawing(pictures);
  await third.drawn.draw(rowOf(21), {});
  third.started[0].answer();
  expect(third.drawn.drawnAnew).toBe(true);
  expect(third.drawn.picture!.cards).toEqual(web(null, rowOf(21)).cards);
  third.drawn.stop();

  // It shows the same picture again, which is as it was left.
  const fourth = drawing(pictures);
  await fourth.drawn.draw(rowOf(21), {});
  expect(fourth.drawn.picture).not.toBeNull();
  expect(fourth.drawn.drawnAnew).toBe(false);
});

test("much that arrives while the map shows is an update all the same (#688 D32)", async () => {
  const { drawn, started } = drawing();
  await drawn.draw(rowOf(4), {});
  started[0].answer();
  const { cards } = drawn.picture!;
  await drawn.draw(rowOf(21), {});
  expect(started[0].orders[1].away).toBe(false);
  started[0].answer();
  expect(drawn.picture!.cards[1]).toEqual(cards[1]);
  expect(drawn.drawnAnew).toBe(false);
});

test("while a map couldn't be drawn the tree showed, so what comes after that counts as missed (#688 D32)", async () => {
  const { drawn, started } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  await drawn.draw(TWO, {});
  started[0].fail("no room");
  await drawn.draw(THREE, {});
  expect(started[0].orders.map((o) => o.away)).toEqual([true, false, true]);
});

/** A square whose corners came one by one, so that drawn from scratch it looks
 * different, and one more system on it. */
const SQUARE: WebMap = mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [3, 4], [1, 4]], { homes: [1] });
const LARGER: WebMap = mapOf([1, 2, 3, 4, 5], [[1, 2], [2, 3], [3, 4], [1, 4], [4, 5]], { homes: [1] });
const LARGEST: WebMap = mapOf([1, 2, 3, 4, 5, 6], [[1, 2], [2, 3], [3, 4], [1, 4], [4, 5], [2, 6]], { homes: [1] });

/** A drawing that shows `SQUARE`, which can be tidied up. */
async function untidy(disk = files()) {
  const all = drawing(new WebPictures(disk));
  for (const map of [ONE, TWO, THREE, SQUARE]) {
    await all.drawn.draw(map, { c1: 20 });
    all.started[0].answer();
  }
  all.started[0].orders.length = 0;
  return { ...all, before: all.drawn.picture! };
}

test("a tidy up draws the map anew from the picture there is, and hands that over for its undo (#688 D51)", async () => {
  const { drawn, started, tidyUps, before } = await untidy();
  drawn.tidyUp();
  expect(started[0].orders).toEqual([{ previous: before, map: SQUARE, labelWidths: { c1: 20 }, signatures: {}, partsKey: "", away: false, tidyUp: true }]);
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

test("a map can be tidied up once its first picture shows, and not while it is", async () => {
  const { drawn, started } = drawing();
  const press = () => {
    const orders = started.flatMap((w) => w.orders).length;
    drawn.tidyUp();
    return started.flatMap((w) => w.orders).length - orders;
  };
  expect([drawn.canTidyUp, press()]).toEqual([false, 0]);
  await drawn.draw(ONE, {});
  expect([drawn.canTidyUp, press()]).toEqual([false, 0]);
  started[0].answer();
  expect([drawn.canTidyUp, press()]).toEqual([true, 1]);
  expect([drawn.canTidyUp, press()]).toEqual([false, 0]);
  started[0].answer();
  // An ordinary update doesn't keep anybody from asking for one.
  await drawn.draw(TWO, {});
  expect(drawn.canTidyUp).toBe(true);
  drawn.stop();
  expect([drawn.canTidyUp, press()]).toEqual([false, 0]);
});

test("the places of a tidy up are saved (#688 D48)", async () => {
  const disk = files();
  const { drawn, started } = await untidy(disk);
  drawn.tidyUp();
  started[0].answer();
  await settled();
  const after = drawing(new WebPictures(disk));
  await after.drawn.draw(SQUARE, {});
  after.started[0].answer();
  expect(after.drawn.picture!.cards).toEqual(drawn.picture!.cards);
});

test("a tidy up that finds nothing better leaves the picture, and says so (#688 D47)", async () => {
  const { drawn, started, tidyUps } = drawing();
  await drawn.draw(ONE, {});
  started[0].answer();
  const { cards } = drawn.picture!;
  drawn.tidyUp();
  started[0].answer();
  expect(drawn.picture!.cards).toEqual(cards);
  expect(drawn.tidying).toBe(false);
  expect(tidyUps).toEqual([null]);
});

test("a change during a tidy up starts it over with the newest map, once at most, and shows with it (#688 D49)", async () => {
  const { drawn, started, tidyUps, before, cards } = await untidy();
  drawn.tidyUp();
  // A name or a mass alone is no change.
  await drawn.draw(structuredClone(SQUARE), { c1: 80 });
  expect(started).toHaveLength(1);

  const larger = contents();
  await drawn.draw(LARGER, { c5: 30 }, larger);
  expect(started[0].stopped).toBe(true);
  expect(started[1].orders).toEqual([{ previous: before, map: LARGER, labelWidths: { c5: 30 }, signatures: {}, partsKey: "", away: false, tidyUp: true }]);
  // An answer that was on its way is out of date.
  started[0].answer();
  expect(drawn.picture).toBe(before);

  await drawn.draw(LARGEST, { c6: 40 });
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
  expect(started[1].orders.slice(1)).toEqual([{ previous: drawn.picture, map: LARGEST, labelWidths: { c6: 40 }, signatures: {}, partsKey: "", away: false }]);
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5", "6"]);
  expect(tidyUps).toHaveLength(1);
});

test("a tidy up during a calculation waits for it, and takes in what has changed since", async () => {
  const { drawn, started, tidyUps, cards } = await untidy();
  await drawn.draw(LARGER, {});
  drawn.tidyUp();
  expect(drawn.tidying).toBe(true);
  await drawn.draw(LARGEST, { c6: 40 });
  expect(started[0].orders).toHaveLength(1);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(tidyUps).toEqual([]);
  const between = drawn.picture;
  expect(started[0].orders.slice(1)).toEqual([
    { previous: between, map: LARGEST, labelWidths: { c6: 40 }, signatures: {}, partsKey: "", away: false, tidyUp: true },
  ]);
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5", "6"]);
  expect(tidyUps).toEqual([between]);
  expect(started[0].orders).toHaveLength(2);
});

test("a map left during a tidy up drops it (#688 D49)", async () => {
  const { drawn, started, tidyUps, before } = await untidy();
  drawn.tidyUp();
  drawn.stop();
  started[0].answer();
  expect(started[0].stopped).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(tidyUps).toEqual([]);
  await drawn.draw(SQUARE, {});
  expect(drawn.picture).toBe(before);
  expect(started).toHaveLength(1);
});

test("a tidy up says so once it has taken 0.4 s, however often it starts over (#688 D49)", async () => {
  vi.useFakeTimers();
  try {
    const { drawn, started } = await untidy();
    drawn.tidyUp();
    vi.advanceTimersByTime(300);
    await drawn.draw(LARGER, {});
    vi.advanceTimersByTime(99);
    expect(drawn.message).toBeNull();
    vi.advanceTimersByTime(1);
    expect(drawn.message).toBe("Tidying up the map…");
    await drawn.draw(LARGEST, {});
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
    await drawn.draw(SQUARE, {});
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
async function tidiedAndChanged() {
  const all = await untidy();
  all.drawn.tidyUp();
  all.started[0].answer();
  await all.drawn.draw(LARGER, {});
  all.started[0].answer();
  all.started[0].orders.length = 0;
  return all;
}

const placesOf = (picture: Picture | null, cards: string[]) => cards.map((id) => picture!.cards[id]);
const CORNERS = ["1", "2", "3", "4"];

test("undoing a tidy up brings back the whole old picture, with what has changed since (#688 D52)", async () => {
  const { drawn, started, before, cards } = await tidiedAndChanged();
  const tidied = drawn.picture;
  drawn.undoTidyUp(before);
  expect(started[0].orders).toEqual([{ previous: tidied, map: LARGER, labelWidths: {}, signatures: {}, partsKey: "", away: false, undoTidyUp: before }]);
  expect(drawn.tidying).toBe(false);
  // A change meanwhile is an ordinary one.
  await drawn.draw(LARGEST, {});
  started[0].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
  expect(started[0].orders.slice(1)).toEqual([{ previous: drawn.picture, map: LARGEST, labelWidths: {}, signatures: {}, partsKey: "", away: false }]);
  started[0].answer();
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
});

test("the undo of a tidy up waits for nothing, as it replaces the whole picture", async () => {
  const { drawn, started, tidyUps, before } = await tidiedAndChanged();
  const tidied = drawn.picture;
  await drawn.draw(LARGEST, {});
  drawn.tidyUp();
  drawn.undoTidyUp(before);
  expect(started[0].stopped).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(started[1].orders).toEqual([{ previous: tidied, map: LARGEST, labelWidths: {}, signatures: {}, partsKey: "", away: false, undoTidyUp: before }]);
  started[1].answer();
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
  expect(started[1].orders).toHaveLength(1);
  expect(tidyUps).toHaveLength(1);
});

test("a map left before its tidy up was undone comes back with the old picture", async () => {
  const disk = files();
  const pictures = new WebPictures(disk);
  const { drawn, started } = drawing(pictures);
  for (const map of [ONE, TWO, THREE, SQUARE]) {
    await drawn.draw(map, {});
    started[0].answer();
  }
  const before = drawn.picture!;
  drawn.tidyUp();
  started[0].answer();
  drawn.undoTidyUp(before);
  drawn.stop();
  await settled();
  // When the map next shows, or after a restart.
  for (const again of [drawing(pictures), drawing(new WebPictures(disk))]) {
    await again.drawn.draw(SQUARE, {});
    again.started[0].answer();
    expect(again.drawn.picture!.cards).toEqual(before.cards);
  }
});

test("the undo of a tidy up isn't lost if the tree is picked before it gets here (#688 D52)", async () => {
  // Rust is asked first, so the page can hear of it after the pick.
  const { drawn, started, before, cards } = await tidiedAndChanged();
  drawn.stop();
  drawn.undoTidyUp(before);
  // Nothing is worked out while the tree shows (D32).
  expect(started).toHaveLength(1);
  expect(drawn.showsTree).toBe(true);
  await drawn.draw(LARGER, {});
  expect(cards()).toBeNull();
  started[1].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
});

test("nor if the web has been picked again by then", async () => {
  const { drawn, started, before, cards } = await tidiedAndChanged();
  drawn.stop();
  await drawn.draw(LARGEST, {});
  drawn.undoTidyUp(before);
  expect(started[1].stopped).toBe(true);
  started[2].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5", "6"]);
  expect(placesOf(drawn.picture, CORNERS)).toEqual(placesOf(before, CORNERS));
});

test("a tidy up or its undo that fails leaves the picture, and what has changed is drawn (#688 D28)", async () => {
  const { drawn, started, errors, tidyUps, before, cards } = await untidy();
  drawn.tidyUp();
  started[0].fail("no room");
  expect(errors).toEqual(["The map can't be tidied up: no room"]);
  expect(drawn.tidying).toBe(false);
  expect(drawn.picture).toBe(before);
  expect(started[0].orders).toHaveLength(1);

  drawn.tidyUp();
  await drawn.draw(LARGER, {});
  started[1].breakDown();
  expect(started[2].orders).toEqual([{ previous: before, map: LARGER, labelWidths: {}, signatures: {}, partsKey: "", away: false }]);
  started[2].answer();
  expect(cards()).toEqual(["1", "2", "3", "4", "5"]);
  expect(tidyUps).toEqual([]);

  drawn.undoTidyUp(before);
  const picture = drawn.picture;
  started[2].fail("no room");
  expect(errors.slice(2)).toEqual(["The tidy up can't be undone: no room"]);
  expect(drawn.picture).toBe(picture);
  expect(drawn.showsTree).toBe(false);
});

test("a tidy up that waits is dropped if the map then can't be drawn", async () => {
  const { drawn, started, errors } = await untidy();
  await drawn.draw(LARGER, {});
  drawn.tidyUp();
  started[0].fail("no room");
  expect(errors).toHaveLength(1);
  expect(drawn.showsTree).toBe(true);
  expect(drawn.tidying).toBe(false);
  expect(started[0].orders).toHaveLength(1);
});
