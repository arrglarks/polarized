import { describe, expect, test, vi } from "vitest";
import { DialogCommand } from "./dialogCommand.svelte";

/** A command that runs until the test settles it. */
function slowCommand() {
  let resolve!: () => void;
  let reject!: (e: unknown) => void;
  const done = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { run: () => done, resolve, reject };
}

/** Esc on a native `<dialog>`: a cancelable `cancel` event. Whether it closes. */
function pressEsc(command: DialogCommand): boolean {
  const esc = new Event("cancel", { cancelable: true });
  command.cancel(esc);
  return !esc.defaultPrevented;
}

describe("DialogCommand", () => {
  test("with no command running, Esc and Cancel close the dialog", () => {
    const command = new DialogCommand(vi.fn());
    expect(pressEsc(command)).toBe(true);
    expect(command.busy).toBe(false);
  });

  test("a running command can't be cancelled from its dialog, which closes once it succeeds", async () => {
    const onClose = vi.fn();
    const command = new DialogCommand(onClose);
    const slow = slowCommand();

    const running = command.run(slow.run);
    expect(command.busy).toBe(true);
    expect(pressEsc(command)).toBe(false);
    expect(onClose).not.toHaveBeenCalled();

    slow.resolve();
    await running;
    expect(onClose).toHaveBeenCalledOnce();
    expect(command.busy).toBe(false);
  });

  test("the dialog closes while its command still counts as running", async () => {
    const busyAtClose: boolean[] = [];
    const command: DialogCommand = new DialogCommand(() => busyAtClose.push(command.busy));
    await command.run(() => Promise.resolve());
    expect(busyAtClose).toEqual([true]);
  });

  test("a failed command keeps the dialog open with its error, and Esc and Cancel work again", async () => {
    const onClose = vi.fn();
    const command = new DialogCommand(onClose);
    const slow = slowCommand();

    const running = command.run(slow.run);
    expect(pressEsc(command)).toBe(false);
    slow.reject({ kind: "Invalid", message: "Not an invite" });
    await running;

    expect(onClose).not.toHaveBeenCalled();
    expect(command.failure).toBe("Not an invite");
    expect(command.busy).toBe(false);
    expect(pressEsc(command)).toBe(true);
  });

  test("a second submit while one runs is ignored", async () => {
    const command = new DialogCommand(vi.fn());
    const slow = slowCommand();
    const second = vi.fn(() => Promise.resolve());

    const running = command.run(slow.run);
    await command.run(second);
    expect(second).not.toHaveBeenCalled();

    slow.resolve();
    await running;
  });

  test("a running command holds Esc back at the keypress too, where Chromium can't let it through", async () => {
    // WebView2 (Windows) fires an uncancelable `cancel` on a second Esc with
    // no click between, so the dialog must stop Esc before it becomes one.
    const command = new DialogCommand(vi.fn());
    const keydown = (key: string) => {
      // Node has no KeyboardEvent; an Event with a `key` is all it reads.
      const event = Object.assign(new Event("keydown", { cancelable: true }), { key });
      command.keydown(event as KeyboardEvent);
      return event.defaultPrevented;
    };
    expect(keydown("Escape")).toBe(false);

    const slow = slowCommand();
    const running = command.run(slow.run);
    expect(keydown("Escape")).toBe(true);
    expect(keydown("Escape")).toBe(true);
    expect(keydown("a")).toBe(false);

    slow.resolve();
    await running;
    expect(keydown("Escape")).toBe(false);
  });

  test("submitting again clears the last failure", async () => {
    const command = new DialogCommand(vi.fn());
    await command.run(() => Promise.reject(new Error("first")));
    expect(command.failure).toBe("first");

    const slow = slowCommand();
    const running = command.run(slow.run);
    expect(command.failure).toBeNull();
    slow.resolve();
    await running;
  });
});
