import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Countdown } from "./countdown.svelte";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

test("a popup shown while the window is out of focus gets its full time once it is back", () => {
  const expired = vi.fn();
  const countdown = new Countdown();
  countdown.hold("window", true);
  countdown.start(15_000, expired);
  expect(countdown.held).toBe(true);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();

  countdown.hold("window", false);
  expect(countdown.held).toBe(false);
  vi.advanceTimersByTime(14_999);
  expect(expired).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(expired).toHaveBeenCalledOnce();
});

test("starting again gives the full time, and only the new one runs out", () => {
  const [first, second] = [vi.fn(), vi.fn()];
  const countdown = new Countdown();
  countdown.start(15_000, first);
  vi.advanceTimersByTime(14_000);
  countdown.start(15_000, second);
  vi.advanceTimersByTime(14_999);
  expect(second).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(second).toHaveBeenCalledOnce();
  expect(first).not.toHaveBeenCalled();
});

test("started again while held, it stays held", () => {
  const expired = vi.fn();
  const countdown = new Countdown();
  countdown.start(15_000, () => {});
  countdown.hold("question", true);
  countdown.start(15_000, expired);
  vi.advanceTimersByTime(60_000);
  expect(expired).not.toHaveBeenCalled();
  countdown.hold("question", false);
  vi.advanceTimersByTime(15_000);
  expect(expired).toHaveBeenCalledOnce();
});
