import { expect, test } from "vitest";
import type { Scene } from "./motion";
import { Playback } from "./playback.svelte";

/** A map of one card at `x`, and one more for each of `more`. */
function scene(x: number, ...more: number[]): Scene {
  const ids = [1, ...more];
  return {
    map: { systems: ids.map((id) => ({ id })), connections: [], unknowns: [], dead_ends: [] },
    picture: { cards: Object.fromEntries(ids.map((id) => [id, { x: id === 1 ? x : 0, y: 0 }])), lines: [] },
  };
}

/** A playback whose time, frames and timers the test runs. */
function played(reducedMotion = false) {
  let now = 0;
  const frames = new Map<number, () => void>();
  const timers = new Map<number, { run: () => void; at: number }>();
  let handles = 0;
  const playback = new Playback({
    now: () => now,
    frame: (run) => (frames.set(++handles, run), handles),
    cancelFrame: (handle) => frames.delete(handle),
    after: (ms, run) => (timers.set(++handles, { run, at: now + ms }), handles),
    cancelAfter: (handle) => timers.delete(handle),
    reducedMotion: () => reducedMotion,
  });
  return {
    playback,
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
