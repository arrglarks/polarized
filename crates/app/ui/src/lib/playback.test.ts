import { expect, test } from "vitest";
import type { Scene } from "./motion";
import type { Point } from "./picture";
import { Playback } from "./playback.svelte";

/** A map of one card at `x`, and one more for each of `more`. */
function scene(x: number, ...more: number[]): Scene {
  const ids = [1, ...more];
  return {
    map: { homes: [1], systems: ids.map((id) => ({ id })), connections: [], unknowns: [], dead_ends: [] },
    picture: { cards: Object.fromEntries(ids.map((id) => [id, { x: id === 1 ? x : 0, y: 0 }])), lines: [] },
  };
}

/** A playback whose time, frames and timers the test runs. */
function played(reducedMotion = false) {
  let now = 0;
  const frames = new Map<number, () => void>();
  const timers = new Map<number, { run: () => void; at: number }>();
  let handles = 0;
  /** How far the view has moved, and will have in the end. */
  const view = { at: 0, end: 0, inHand: false };
  const followed = {
    looking: () => ({ selected: null, middle: { x: 0, y: 0 } }),
    inHand: () => view.inHand,
    move(by: Point, left: Point) {
      view.at += by.x;
      view.end = view.at + left.x;
    },
  };
  const playback = new Playback(followed, {
    now: () => now,
    frame: (run) => (frames.set(++handles, run), handles),
    cancelFrame: (handle) => frames.delete(handle),
    after: (ms, run) => (timers.set(++handles, { run, at: now + ms }), handles),
    cancelAfter: (handle) => timers.delete(handle),
    reducedMotion: () => reducedMotion,
  });
  return {
    playback,
    view,
    frames,
    timers,
    /** Time moves on to `to`, with a frame drawn there. */
    go(to: number) {
      now = to;
      for (const [handle, { run, at }] of [...timers]) if (at <= now && timers.delete(handle)) run();
      for (const [handle, run] of [...frames]) if (frames.delete(handle)) run();
    },
  };
}

test("it draws a frame at a time while an update plays, and none after", () => {
  const { playback, frames, go } = played();
  playback.show(scene(0));
  expect(playback.moving).toBeNull();
  expect(frames.size).toBe(0);

  playback.update(scene(100));
  expect(playback.moving?.cards[1].x).toBe(0);
  go(250);
  expect(playback.moving?.cards[1].x).toBe(50);
  expect(frames.size).toBe(1);
  go(600);
  expect(playback.moving).toBeNull();
  expect(frames.size).toBe(0);
});

test("one frame is waited for at a time, however many updates arrive", () => {
  const { playback, frames } = played();
  playback.show(scene(0));
  playback.update(scene(100));
  playback.update(scene(200));
  expect(frames.size).toBe(1);
});

test("marks go after 3 s, without a frame being drawn for them", () => {
  const { playback, frames, timers, go } = played(true);
  playback.show(scene(0));
  playback.update(scene(0, 2));
  expect(playback.moving).toBeNull();
  expect(playback.marked).toEqual(new Set(["2"]));
  expect(frames.size).toBe(0);
  go(1_000);
  playback.update(scene(0, 2, 3));
  expect(playback.marked).toEqual(new Set(["2", "3"]));
  go(3_000);
  expect(playback.marked).toEqual(new Set(["3"]));
  go(4_000);
  expect(playback.marked).toEqual(new Set());
  expect(timers.size).toBe(0);
});

test("showing a scene ends what plays and what is marked", () => {
  const { playback, frames, timers } = played();
  playback.show(scene(0));
  playback.update(scene(100, 2));
  playback.show(scene(500, 2, 3));
  expect(playback.moving).toBeNull();
  expect(playback.marked).toEqual(new Set());
  expect(frames.size + timers.size).toBe(0);
});

test("with nothing shown yet, an update only shows", () => {
  const { playback } = played();
  playback.update(scene(100));
  expect(playback.moving).toBeNull();
  expect(playback.marked).toEqual(new Set());
});

test("the view moves along with the held card, frame by frame, and knows where it will end", () => {
  const { playback, view, go } = played();
  playback.show(scene(0));
  playback.update(scene(100));
  expect(view).toMatchObject({ at: 0, end: 100 });
  go(250);
  expect(playback.moving?.cards[1].x).toBe(50);
  expect(view).toMatchObject({ at: 50, end: 100 });
  // An update between two frames goes on from there.
  go(300);
  playback.update(scene(0));
  expect(view.at).toBeCloseTo(playback.moving!.cards[1].x);
  expect(view.end).toBeCloseTo(0);
  go(900);
  expect(view.at).toBeCloseTo(0);
});

test("with reduced motion the view is in its new place at once", () => {
  const { playback, view } = played(true);
  playback.show(scene(0));
  playback.update(scene(100));
  expect(playback.moving).toBeNull();
  expect(view).toMatchObject({ at: 100, end: 100 });
});

test("once the user has moved the view, it stays where they put it for the rest of the update", () => {
  const { playback, view, go } = played();
  playback.show(scene(0));
  playback.update(scene(100));
  go(250);
  // Their move comes a moment after the last frame.
  view.inHand = true;
  go(350);
  expect(view.at).toBe(50);
  view.inHand = false;
  go(600);
  expect(view.at).toBe(50);
  playback.update(scene(200));
  go(1_200);
  expect(view.at).toBe(150);

  // With a button that moves it at once, there is no hand to see.
  playback.update(scene(0));
  playback.viewMoved();
  go(1_800);
  expect(view.at).toBe(150);
});

test("an update that starts during a pan doesn't move the view", () => {
  const { playback, view, go } = played();
  view.inHand = true;
  playback.show(scene(0));
  playback.update(scene(100));
  view.inHand = false;
  go(250);
  go(600);
  expect(view.at).toBe(0);
});

test("after nothing has shown, the next map is there at once, unmarked (#688 D33)", () => {
  const { playback, frames, timers, go } = played();
  playback.show(scene(0));
  playback.update(scene(500, 2));
  go(100);
  playback.clear();
  expect([playback.moving, playback.marked.size, frames.size, timers.size]).toEqual([null, 0, 0, 0]);
  playback.update(scene(0, 2, 3));
  expect([playback.moving, playback.marked.size]).toEqual([null, 0]);
  playback.update(scene(500, 2, 3));
  expect(playback.moving).not.toBeNull();
});
