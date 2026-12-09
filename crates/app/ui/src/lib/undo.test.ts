import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { holdTimer, removedText, UNDO_MS } from "./undo";

describe("removedText", () => {
  test("counts what went", () => {
    expect(removedText({ systems: 5, connections: 6 })).toBe(
      "Removed 5 systems and 6 connections",
    );
    expect(removedText({ systems: 1, connections: 2 })).toBe(
      "Removed 1 system and 2 connections",
    );
  });

  test("a removal that took no system says only the connection went", () => {
    expect(removedText({ systems: 0, connections: 1 })).toBe("Removed the connection");
  });
});

describe("holdTimer", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  test("the toast shows for about 15 s", () => {
    expect(UNDO_MS).toBe(15_000);
    const expired = vi.fn();
    holdTimer(UNDO_MS, expired);
    vi.advanceTimersByTime(14_999);
    expect(expired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("it stays while held, then runs out what was left", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    vi.advanceTimersByTime(10_000);
    timer.hold();
    vi.advanceTimersByTime(60_000);
    expect(expired).not.toHaveBeenCalled();
    timer.release();
    vi.advanceTimersByTime(4_999);
    expect(expired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("a stopped timer never runs out", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    timer.stop();
    timer.release();
    vi.advanceTimersByTime(60_000);
    expect(expired).not.toHaveBeenCalled();
  });
});
