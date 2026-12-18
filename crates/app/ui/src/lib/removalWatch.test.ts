import { describe, expect, test, vi } from "vitest";
import { RemovalWatch } from "./removalWatch";

const closed = { asking: false, busy: false };
const asking = { asking: true, busy: false };
const confirming = { asking: true, busy: true };

describe("RemovalWatch", () => {
  test("the question opens when the preview becomes this control's", () => {
    const watch = new RemovalWatch();
    expect(watch.seen(false, closed)).toBeNull();
    expect(watch.seen(true, closed)).toBe("ask");
    expect(watch.seen(true, asking)).toBeNull();
  });

  test("a preview already this control's when it appears opens it too", () => {
    expect(new RemovalWatch().seen(true, closed)).toBe("ask");
  });

  test("once cancelled it doesn't open again while the old preview lingers", () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    expect(watch.seen(true, closed)).toBeNull();
    expect(watch.seen(false, closed)).toBeNull();
    expect(watch.seen(true, closed)).toBe("ask");
  });

  test("a preview that stops being this control's closes the question as a Cancel", () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    expect(watch.seen(false, asking)).toBe("cancel");
  });

  test("while confirming, the preview going is the answer, not a Cancel", async () => {
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    const gone = watch.gone();
    let done = false;
    void gone.then(() => (done = true));
    expect(watch.seen(true, confirming)).toBeNull();
    await Promise.resolve();
    expect(done).toBe(false);

    expect(watch.seen(false, confirming)).toBeNull();
    await gone;
    expect(done).toBe(true);
  });

  test("waiting for the preview to go gives up after a while", async () => {
    vi.useFakeTimers();
    const watch = new RemovalWatch();
    watch.seen(true, closed);
    const gone = watch.gone(2000);
    vi.advanceTimersByTime(2000);
    await gone;
    vi.useRealTimers();
  });
});
