import { describe, expect, test, vi } from "vitest";
import { CommandRun } from "./commandRun.svelte";

describe("CommandRun", () => {
  test("is busy from the call until the command succeeds, and says it did", async () => {
    const run = new CommandRun();
    let finish = () => {};
    const running = run.run(() => new Promise<void>((resolve) => (finish = resolve)));
    expect(run.busy).toBe(true);

    finish();
    expect(await running).toBe(true);
    expect(run.busy).toBe(false);
    expect(run.failure).toBeNull();
  });

  test("a failed command leaves why, until the next run or until cleared", async () => {
    const run = new CommandRun();
    const refuse = () => Promise.reject({ kind: "Invalid", message: "Not an invite" });

    expect(await run.run(refuse)).toBe(false);
    expect(run.failure).toBe("Not an invite");
    expect(run.busy).toBe(false);

    const again = run.run(() => Promise.resolve());
    expect(run.failure).toBeNull();
    await again;

    await run.run(refuse);
    run.failure = null;
    expect(run.failure).toBeNull();
  });

  test("a command started while one runs is ignored", async () => {
    const run = new CommandRun();
    let finish = () => {};
    const first = run.run(() => new Promise<void>((resolve) => (finish = resolve)));
    const second = vi.fn(() => Promise.resolve());

    expect(await run.run(second)).toBe(false);
    expect(second).not.toHaveBeenCalled();
    expect(run.busy).toBe(true);

    finish();
    expect(await first).toBe(true);
  });
});
