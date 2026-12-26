import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Countdown } from "./countdown.svelte";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

/** A countdown just started, and what it calls when it runs out. */
function started() {
  const expired = vi.fn();
  const countdown = new Countdown();
  countdown.start(expired);
  return { countdown, expired };
}

test("a popup shows for 15 s", () => {
  const { expired } = started();
  vi.advanceTimersByTime(14_999);
  expect(expired).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(expired).toHaveBeenCalledOnce();
});

test("it stays while held, then runs out what was left", () => {
  const { countdown, expired } = started();
  vi.advanceTimersByTime(10_000);
  countdown.hold("pointer", true);
  expect(countdown.held).toBe(true);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();
  countdown.hold("pointer", false);
  expect(countdown.held).toBe(false);
  vi.advanceTimersByTime(4_999);
  expect(expired).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(expired).toHaveBeenCalledOnce();
});

test("it stays until both the pointer and focus have left", () => {
  const { countdown, expired } = started();
  countdown.hold("pointer", true);
  countdown.hold("focus", true);
  countdown.hold("pointer", false);
  expect(countdown.held).toBe(true);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();
  countdown.hold("focus", false);
  vi.advanceTimersByTime(15_000);
  expect(expired).toHaveBeenCalledOnce();
});

test("holding twice for the same reason needs one release", () => {
  const { countdown, expired } = started();
  countdown.hold("focus", true);
  countdown.hold("focus", true);
  countdown.hold("focus", false);
  vi.advanceTimersByTime(15_000);
  expect(expired).toHaveBeenCalledOnce();
});

test("a stopped countdown never runs out", () => {
  const { countdown, expired } = started();
  countdown.stop();
  countdown.hold("pointer", false);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();
});

test("a popup shown while the window is out of focus gets its full time once it is back", () => {
  const expired = vi.fn();
  const countdown = new Countdown();
  countdown.hold("window", true);
  countdown.start(expired);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();
  countdown.hold("window", false);
  vi.advanceTimersByTime(14_999);
  expect(expired).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(expired).toHaveBeenCalledOnce();
});

test("starting again gives the full time, and only the new one runs out", () => {
  const { countdown, expired } = started();
  const again = vi.fn();
  vi.advanceTimersByTime(14_000);
  countdown.start(again);
  vi.advanceTimersByTime(14_999);
  expect(again).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(again).toHaveBeenCalledOnce();
  expect(expired).not.toHaveBeenCalled();
});
