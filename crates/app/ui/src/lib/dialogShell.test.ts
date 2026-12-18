import { describe, expect, test, vi } from "vitest";
import { DialogShell } from "./dialogShell.svelte";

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

/** Somewhere focus can go, recording whether it got it. */
function place(isConnected = true) {
  return { isConnected, focus: vi.fn() };
}

/** A `<dialog>` stand-in that records its calls. */
function fakeDialog(log: string[] = []) {
  return {
    showModal: vi.fn(() => log.push("showModal")),
    close: vi.fn(() => log.push("close")),
  };
}

/** Esc on a native `<dialog>`: a cancelable `cancel` event. */
function cancelEvent() {
  return new Event("cancel", { cancelable: true });
}

function open(opener = place(), fallback = place()) {
  const onClose = vi.fn();
  const shell = new DialogShell({ opener, onClose, fallback: () => fallback });
  const dialog = fakeDialog();
  shell.open(dialog);
  return { shell, dialog, onClose, opener, fallback };
}

describe("DialogShell", () => {
  test("opening shows the dialog as a modal", () => {
    const { dialog } = open();
    expect(dialog.showModal).toHaveBeenCalledOnce();
  });

  test("Esc closes the dialog itself and puts focus back on its opener", () => {
    const { shell, dialog, onClose, opener } = open();
    const esc = cancelEvent();
    shell.cancel(esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(dialog.close).toHaveBeenCalledOnce();
    expect(opener.focus).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledOnce();
  });

  test("focus goes back after the modal closes, since nothing outside it can take focus before", () => {
    const log: string[] = [];
    const opener = { isConnected: true, focus: () => log.push("focus") };
    const shell = new DialogShell({ opener, onClose: () => log.push("onClose") });
    shell.open(fakeDialog(log));
    shell.dismiss();
    expect(log).toEqual(["showModal", "close", "focus", "onClose"]);
  });

  test("when its opener has gone, focus goes to the fallback", () => {
    const { shell, fallback } = open(place(false));
    shell.dismiss();
    expect(fallback.focus).toHaveBeenCalledOnce();
  });

  test("Esc and Cancel do nothing while its command runs, and it closes once the command succeeds", async () => {
    const { shell, dialog, onClose, opener } = open();
    const slow = slowCommand();
    const running = shell.run(slow.run);

    const esc = cancelEvent();
    shell.cancel(esc);
    expect(esc.defaultPrevented).toBe(true);
    shell.dismiss();
    expect(dialog.close).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    slow.resolve();
    await running;
    expect(dialog.close).toHaveBeenCalledOnce();
    expect(opener.focus).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledOnce();
  });

  test("a failed command keeps it open with the error, and Cancel works again", async () => {
    const { shell, onClose } = open();
    await shell.run(() => Promise.reject({ kind: "Invalid", message: "Not an invite" }));
    expect(onClose).not.toHaveBeenCalled();
    expect(shell.failure).toBe("Not an invite");
    expect(shell.busy).toBe(false);
    shell.dismiss();
    expect(onClose).toHaveBeenCalledOnce();
  });

  test("it closes only once", () => {
    const { shell, dialog, onClose } = open();
    shell.dismiss();
    shell.cancel(cancelEvent());
    expect(dialog.close).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledOnce();
  });

  test("a running command holds Esc back at the keypress too", async () => {
    const { shell } = open();
    const keydown = (key: string) => {
      const event = Object.assign(new Event("keydown", { cancelable: true }), { key });
      shell.keydown(event as KeyboardEvent);
      return event.defaultPrevented;
    };
    expect(keydown("Escape")).toBe(false);
    const slow = slowCommand();
    const running = shell.run(slow.run);
    expect(keydown("Escape")).toBe(true);
    slow.resolve();
    await running;
  });
});
