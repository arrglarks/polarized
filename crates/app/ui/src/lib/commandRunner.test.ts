import { describe, expect, test, vi } from "vitest";
import { CommandRunner } from "./commandRunner.svelte";

describe("CommandRunner", () => {
  test("is busy from the call until the command succeeds, and says it did", async () => {
    const runner = new CommandRunner();
    let finish = () => {};
    const running = runner.run(() => new Promise<void>((resolve) => (finish = resolve)));
    expect(runner.busy).toBe(true);

    finish();
    expect(await running).toBe(true);
    expect(runner.busy).toBe(false);
    expect(runner.failure).toBeNull();
  });

  test("a failed command leaves why, until the next run or until cleared", async () => {
    const runner = new CommandRunner();
    const refuse = () => Promise.reject({ kind: "Invalid", message: "Not an invite" });

    expect(await runner.run(refuse)).toBe(false);
    expect(runner.failure).toBe("Not an invite");
    expect(runner.busy).toBe(false);

    const again = runner.run(() => Promise.resolve());
    expect(runner.failure).toBeNull();
    await again;

    await runner.run(refuse);
    runner.failure = null;
    expect(runner.failure).toBeNull();
  });

  test("a command started while one runs is ignored", async () => {
    const runner = new CommandRunner();
    let finish = () => {};
    const first = runner.run(() => new Promise<void>((resolve) => (finish = resolve)));
    const second = vi.fn(() => Promise.resolve());

    expect(await runner.run(second)).toBe(false);
    expect(second).not.toHaveBeenCalled();
    expect(runner.busy).toBe(true);

    finish();
    expect(await first).toBe(true);
  });
});
