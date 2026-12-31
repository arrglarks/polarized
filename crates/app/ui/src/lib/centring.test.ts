import { describe, expect, test } from "vitest";
import type { Viewport } from "@xyflow/svelte";
import { autoCentre, Centring } from "./centring.svelte";
import { Choice } from "./choice.svelte";
import type { Point } from "./picture";
import { centredOn } from "./viewports";

const CANVAS = { width: 1000, height: 600 };
const A = "31000001";
const B = "31000002";

/** A map view with system A's and B's cards, whose time, frames and pans the
 * test runs. A pan takes as long as it is asked to. */
function mapView(reducedMotion = false) {
  const state = {
    now: 0,
    cards: { [A]: { x: 0, y: 0 }, [B]: { x: 900, y: 300 } } as Record<string, Point>,
    viewport: { x: 0, y: 0, zoom: 0.5 } as Viewport,
    ready: true,
    /** The user has the map in hand. */
    held: false,
    /** An update of the map plays. */
    moving: false,
    /** Where the canvas starts, past a panel on the left. */
    inset: 0,
    /** Every pan asked for. */
    pans: [] as { to: Viewport; ms: number }[],
  };
  let running: { to: Viewport; ends: number; done: (ok: boolean) => void } | null = null;
  const frames = new Map<number, () => void>();
  let handles = 0;
  const end = (ok: boolean) => {
    const was = running;
    running = null;
    was?.done(ok);
  };
  const start = (to: Viewport, ms: number) => {
    end(false);
    return new Promise<boolean>((done) => {
      if (ms === 0) {
        state.viewport = to;
        done(true);
      } else running = { to, ends: state.now + ms, done };
    });
  };
  const centring = new Centring(
    {
      aim: (card, zoom) => (card in state.cards ? centredOn(state.cards[card], CANVAS, zoom) : null),
      viewport: () => state.viewport,
      ready: () => state.ready,
      held: () => state.held,
      busy: () => state.held || running !== null,
      inset: () => state.inset,
      moving: () => state.moving,
      pan(to, { ms }) {
        state.pans.push({ to, ms });
        return start(to, ms);
      },
    },
    {
      frame: (run) => (frames.set(++handles, run), handles),
      cancelFrame: (handle) => frames.delete(handle),
      reducedMotion: () => reducedMotion,
    },
  );
  const shown = { on: true, followed: { card: A, name: "Bee" } as { card: string; name: string } | null, canvas: 0, empty: false };
  return {
    centring,
    state,
    frames,
    /** The map shows, or has changed: what is given differs from before. */
    shows(change: Partial<typeof shown> = {}) {
      Object.assign(shown, change);
      centring.shows({ ...shown });
    },
    jump(card: string | null, name = "Bee") {
      this.shows({ followed: card === null ? null : { card, name } });
    },
    /** `ms` pass, with a frame every 10. */
    async pass(ms: number) {
      for (const until = state.now + ms; state.now < until; ) {
        state.now += 10;
        if (running && state.now >= running.ends) {
          state.viewport = running.to;
          end(true);
        }
        await Promise.resolve();
        await Promise.resolve();
        for (const [handle, run] of [...frames]) if (frames.delete(handle)) run();
        await Promise.resolve();
        await Promise.resolve();
      }
    },
    /** The user's hand, or another control, takes over from a pan halfway. */
    interrupt(to: Viewport = { ...state.viewport, x: state.viewport.x - 7 }) {
      state.viewport = to;
      end(false);
      centring.viewMoved();
    },
    /** The canvas goes, with the pan on it, and there is another. */
    rebuild: () => void (running = null),
    /** Another control's pan starts. */
    otherPan: (to: Viewport, ms: number) => void start(to, ms),
    /** Whether the view has `card` in the middle, at zoom `zoom`. */
    centredOn: (card: string, zoom = 0.5) =>
      expect(state.viewport).toEqual(centredOn(state.cards[card], CANVAS, zoom)),
  };
}

/** One that has opened on A with auto-centre on, and is at rest there. */
async function opened(reducedMotion = false) {
  const map = mapView(reducedMotion);
  map.shows();
  await map.pass(100);
  map.state.pans = [];
  return map;
}

describe("with auto-centre on", () => {
  test("a jump ends with the new system's card in the middle, at the same zoom", async () => {
    const map = await opened();
    map.jump(B);
    await map.pass(1_000);
    map.centredOn(B);
    expect(map.state.pans).toHaveLength(1);
    expect(map.state.pans[0].ms).toBeGreaterThan(0);
    expect(map.frames.size).toBe(0);
  });

  test("another character becoming the followed one centres, in the same system too", async () => {
    const map = await opened();
    map.interrupt();
    map.jump(A, "Cee");
    await map.pass(1_000);
    map.centredOn(A);
  });

  test("an edit that only shifts the card doesn't centre", async () => {
    const map = await opened();
    map.state.cards[A] = { x: 50, y: 50 };
    map.shows();
    await map.pass(1_000);
    expect(map.state.pans).toEqual([]);
  });

  test("after a move by hand the view stays there until the next jump", async () => {
    const map = await opened();
    const there = { x: 5, y: 6, zoom: 0.8 };
    map.interrupt(there);
    map.shows();
    await map.pass(1_000);
    expect(map.state.viewport).toEqual(there);
    map.jump(B);
    await map.pass(1_000);
    map.centredOn(B, 0.8);
  });

  test("a jump while the user has the map in hand centres once they let go", async () => {
    const map = await opened();
    map.state.held = true;
    map.jump(B);
    await map.pass(1_000);
    expect(map.state.pans).toEqual([]);
    map.state.viewport = { x: 1, y: 2, zoom: 0.7 };
    map.state.held = false;
    await map.pass(1_000);
    map.centredOn(B, 0.7);
  });

  test("a jump during a double-click's zoom waits for it, and keeps the zoom it ends at", async () => {
    const map = await opened();
    map.otherPan({ x: 0, y: 0, zoom: 1 }, 250);
    map.jump(B);
    await map.pass(200);
    expect(map.state.pans).toEqual([]);
    await map.pass(1_000);
    map.centredOn(B, 1);
  });

  test("a hand on the map while it centres only puts that off", async () => {
    const map = await opened();
    map.jump(B);
    await map.pass(100);
    map.state.held = true;
    map.interrupt();
    await map.pass(1_000);
    map.state.held = false;
    await map.pass(1_000);
    map.centredOn(B);
  });

  test("another control that moves the map while it centres has the last word", async () => {
    const map = await opened();
    map.jump(B);
    await map.pass(100);
    const fitted = { x: 3, y: 4, zoom: 0.3 };
    map.interrupt(fitted);
    await map.pass(1_000);
    expect(map.state.viewport).toEqual(fitted);
  });

  test("a second jump during the first one's pan ends on the second system", async () => {
    const map = await opened();
    map.jump(B);
    await map.pass(100);
    map.jump(A);
    await map.pass(1_000);
    map.centredOn(A);
  });

  test("it ends on the card's final place, however the map changes meanwhile", async () => {
    const map = await opened();
    map.state.moving = true;
    map.jump(B);
    await map.pass(100);
    // During the pan.
    map.state.cards[B] = { x: 500, y: 0 };
    map.shows();
    await map.pass(700);
    map.centredOn(B);
    // After it, while the update still plays and takes the view along.
    map.state.cards[B] = { x: 400, y: 100 };
    map.shows();
    map.state.viewport = { ...map.state.viewport, x: map.state.viewport.x + 30 };
    await map.pass(100);
    map.state.moving = false;
    await map.pass(1_000);
    map.centredOn(B);
    expect(map.frames.size).toBe(0);
  });

  test("a move by hand after the pan, while the update still plays, stays", async () => {
    const map = await opened();
    map.state.moving = true;
    map.jump(B);
    await map.pass(500);
    const there = { x: 5, y: 6, zoom: 0.8 };
    map.interrupt(there);
    map.state.moving = false;
    await map.pass(1_000);
    expect(map.state.viewport).toEqual(there);
  });

  test("with nothing to centre on it waits, and centres when the card is back", async () => {
    const map = await opened();
    map.jump(null);
    await map.pass(100);
    map.interrupt();
    await map.pass(1_000);
    expect(map.state.pans).toEqual([]);
    map.jump(A);
    await map.pass(1_000);
    map.centredOn(A);
  });

  test("a card that goes before its turn isn't centred on", async () => {
    const map = await opened();
    map.state.held = true;
    map.jump(B);
    await map.pass(50);
    delete map.state.cards[B];
    map.jump(null);
    map.state.held = false;
    await map.pass(1_000);
    expect(map.state.pans).toEqual([]);
    expect(map.frames.size).toBe(0);
  });

  test("with reduced motion it is there at once", async () => {
    const map = await opened(true);
    map.jump(B);
    await map.pass(10);
    map.centredOn(B);
  });
});

describe("as a map opens with auto-centre on", () => {
  test("it is on the character at once, at the zoom the map had", async () => {
    const map = mapView();
    map.state.viewport = { x: 70, y: 80, zoom: 0.6 };
    map.shows({ followed: { card: B, name: "Bee" } });
    await map.pass(10);
    map.centredOn(B, 0.6);
  });

  test("a map that is to be fitted is fitted first, for its zoom", async () => {
    const map = mapView();
    map.state.ready = false;
    map.shows();
    await map.pass(100);
    expect(map.state.pans).toEqual([]);
    map.state.viewport = { x: 1, y: 2, zoom: 0.9 };
    map.state.ready = true;
    await map.pass(10);
    map.centredOn(A, 0.9);
  });

  test("a web centres once its first picture has the card", async () => {
    const map = mapView();
    map.shows({ followed: null, empty: true });
    await map.pass(1_000);
    expect(map.state.pans).toEqual([]);
    map.shows({ followed: { card: A, name: "Bee" }, empty: false });
    await map.pass(10);
    map.centredOn(A);
  });

  test("a rebuilt canvas counts as one, even during a pan", async () => {
    const map = await opened();
    map.jump(B);
    await map.pass(100);
    map.state.ready = false;
    map.rebuild();
    map.shows({ canvas: 1 });
    map.state.viewport = { x: 1, y: 2, zoom: 0.9 };
    map.state.ready = true;
    await map.pass(10);
    map.centredOn(B, 0.9);
  });

  test("a click's pan goes with the canvas it was on", async () => {
    const map = mapView();
    map.shows({ on: false });
    map.centring.centreOn(B);
    map.rebuild();
    map.shows({ canvas: 1 });
    expect(map.centring.inMiddle(B)).toBe(false);
  });

  test("a character that shows up later is panned to", async () => {
    const map = mapView();
    map.shows({ followed: null });
    await map.pass(100);
    map.jump(A);
    await map.pass(1_000);
    expect(map.state.pans.map((p) => p.ms)).toEqual([300]);
    map.centredOn(A);
  });
});

test("with auto-centre off neither opening a map, a jump nor switching it on moves the view", async () => {
  const map = mapView();
  map.shows({ on: false });
  await map.pass(100);
  map.jump(B);
  await map.pass(1_000);
  map.shows({ on: true });
  await map.pass(1_000);
  expect(map.state.pans).toEqual([]);
});

test("switched off, it no longer goes where it was to go", async () => {
  const map = await opened();
  map.state.held = true;
  map.jump(B);
  map.shows({ on: false });
  map.state.held = false;
  await map.pass(1_000);
  expect(map.state.pans).toEqual([]);
});

test("switched off during its pan, the view stays put", async () => {
  const map = await opened();
  map.jump(B);
  await map.pass(100);
  const there = (map.state.viewport = { x: 1, y: 2, zoom: 0.5 });
  map.shows({ on: false });
  await map.pass(1_000);
  expect(map.state.viewport).toEqual(there);
});

describe("a click", () => {
  test("centres on a card at the zoom there is, with auto-centre off too", async () => {
    const map = mapView();
    map.shows({ on: false });
    expect(map.centring.inMiddle(B)).toBe(false);
    map.centring.centreOn(B);
    await map.pass(1_000);
    map.centredOn(B);
    expect(map.centring.inMiddle(B)).toBe(true);
    expect(map.frames.size).toBe(0);
  });

  test("has its card count as in the middle from the start of the pan", async () => {
    const map = mapView();
    map.shows({ on: false });
    map.centring.centreOn(B);
    expect(map.centring.inMiddle(B)).toBe(true);
    expect(map.centring.inMiddle(A)).toBe(false);
    // The user takes over: it isn't on its way there any more.
    map.state.held = true;
    map.interrupt();
    await map.pass(10);
    expect(map.centring.inMiddle(B)).toBe(false);
    map.state.held = false;
    await map.pass(1_000);
    expect(map.state.pans).toHaveLength(1);
  });

  test("a second one, on another card, keeps the zoom the first set out with", async () => {
    const map = mapView();
    map.shows({ on: false });
    map.centring.centreOn(B);
    await map.pass(100);
    // Svelte Flow zooms out for a moment on a long way.
    map.state.viewport = { x: 1, y: 2, zoom: 0.4 };
    map.centring.centreOn(A);
    await map.pass(1_000);
    map.centredOn(A, 0.5);
  });

  test("still gets there when a panel moves the middle on the way", async () => {
    const map = mapView();
    map.shows({ on: false });
    map.centring.centreOn(B);
    await map.pass(100);
    map.state.inset = 330;
    // Zoomed out for a moment, as on a long way.
    map.interrupt({ x: 1, y: 2, zoom: 0.4 });
    await map.pass(1_000);
    map.centredOn(B, 0.5);
  });

  test("gives way to the user, even if the card has moved meanwhile", async () => {
    const map = mapView();
    map.shows({ on: false });
    map.centring.centreOn(B);
    await map.pass(100);
    map.state.cards[B] = { x: 700, y: 300 };
    const fitted = { x: 3, y: 4, zoom: 0.3 };
    map.interrupt(fitted);
    await map.pass(1_000);
    expect(map.state.viewport).toEqual(fitted);
  });
});

test("a card a few px from the middle counts as in it", () => {
  const map = mapView();
  const middle = centredOn({ x: 0, y: 0 }, CANVAS, 0.5);
  map.state.viewport = { ...middle, x: middle.x + 3 };
  expect(map.centring.inMiddle(A)).toBe(true);
  map.state.viewport = { ...middle, x: middle.x + 30 };
  expect(map.centring.inMiddle(A)).toBe(false);
  expect(map.centring.inMiddle("group:1")).toBe(false);
});

test("once the map leaves the page nothing is left to run", async () => {
  const map = await opened();
  map.state.held = true;
  map.jump(B);
  map.centring.stop();
  expect(map.frames.size).toBe(0);
});

test("auto-centre is off until it is switched on, and that is kept", () => {
  expect(autoCentre.value).toBe("off");
  const saved = new Map<string, string>();
  const storage = { getItem: (k: string) => saved.get(k) ?? null, setItem: (k: string, v: string) => void saved.set(k, v) };
  new Choice(autoCentre.setting, { storage }).pick("on");
  expect(new Choice(autoCentre.setting, { storage }).value).toBe("on");
});
