import { describe, expect, test, vi } from "vitest";
import { ClosingHooks } from "./closingSurface";

describe("ClosingHooks", () => {
  test("with nothing to commit, the surface may close at once", () => {
    const hooks = new ClosingHooks();
    const cancel = vi.fn();
    hooks.add(cancel);
    expect(hooks.run()).toBe(true);
    expect(cancel).toHaveBeenCalledOnce();
  });

  test("waits for every field's commit, and says whether all landed", async () => {
    const hooks = new ClosingHooks();
    hooks.add(() => Promise.resolve(true));
    const failing = hooks.add(() => Promise.resolve(false));
    expect(await hooks.run()).toBe(false);
    failing();
    expect(await hooks.run()).toBe(true);
  });

  test("a field that isn't being edited has nothing to wait for", () => {
    const hooks = new ClosingHooks();
    hooks.add(() => undefined);
    expect(hooks.run()).toBe(true);
  });
});
