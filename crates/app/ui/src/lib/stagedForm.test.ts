import { describe, expect, test, vi } from "vitest";
import { StagedForm } from "./stagedForm.svelte";

/** A field as the form reads it: its tag, its type and its value. */
function field(tagName: string, value = "", type = "text") {
  return {
    tagName,
    type,
    value,
    dispatchEvent: vi.fn(() => true),
  };
}

/** A key press on `target`. Node has no KeyboardEvent. */
function key(name: string, target: object, { isComposing = false } = {}) {
  const event = Object.assign(new Event("keydown", { cancelable: true }), {
    key: name,
    isComposing,
  });
  Object.defineProperty(event, "target", { value: target });
  return event as unknown as KeyboardEvent;
}

/** A form whose verb resolves, and whose Cancel is a spy. */
function form(apply: () => Promise<unknown> = () => Promise.resolve()) {
  const cancel = vi.fn();
  const done = vi.fn();
  const staged = new StagedForm(apply, { done, cancel });
  const press = (name: string, target: object, opts?: { isComposing?: boolean }) => {
    const event = key(name, target, opts);
    return staged.keydown(event).then(() => event);
  };
  return { staged, cancel, done, press };
}

describe("StagedForm", () => {
  test("Enter in a single-line field presses the verb", async () => {
    const apply = vi.fn(() => Promise.resolve());
    const { press, done } = form(apply);

    const event = await press("Enter", field("INPUT", "ABC-123"));
    expect(apply).toHaveBeenCalledOnce();
    expect(event.defaultPrevented).toBe(true);
    expect(done).toHaveBeenCalledOnce();
  });

  test("Enter on a select or a button doesn't press the verb", async () => {
    const apply = vi.fn(() => Promise.resolve());
    const { press } = form(apply);

    await press("Enter", field("SELECT", "Wormhole"));
    await press("Enter", field("BUTTON", "", "button"));
    expect(apply).not.toHaveBeenCalled();
  });

  test("Esc clears a field you've typed in and keeps the form open", async () => {
    const { press, cancel } = form();
    const typed = field("INPUT", "ABC");

    const event = await press("Escape", typed);
    expect(typed.value).toBe("");
    // So the field's binding sees it.
    expect(typed.dispatchEvent).toHaveBeenCalledOnce();
    expect(event.defaultPrevented).toBe(true);
    expect(cancel).not.toHaveBeenCalled();
  });

  test("Esc in an empty field, or on a select, cancels the form", async () => {
    const { press, cancel } = form();

    const event = await press("Escape", field("INPUT", ""));
    expect(cancel).toHaveBeenCalledOnce();
    expect(event.defaultPrevented).toBe(true);
    await press("Escape", field("SELECT", "Wormhole"));
    expect(cancel).toHaveBeenCalledTimes(2);
  });

  test("keys while composing, or already handled inside, are left alone", async () => {
    const apply = vi.fn(() => Promise.resolve());
    const { staged, press, cancel } = form(apply);

    await press("Enter", field("INPUT", "ABC"), { isComposing: true });
    const handled = key("Escape", field("INPUT", "ABC"));
    handled.preventDefault();
    await staged.keydown(handled);
    expect(apply).not.toHaveBeenCalled();
    expect(cancel).not.toHaveBeenCalled();
  });

  test("a refused verb keeps the form open with the error", async () => {
    const apply = vi.fn(() =>
      Promise.reject({ kind: "InvalidArgument", message: "Jita already has ABC-123. Edit it on its row." }),
    );
    const { staged, done } = form(apply);

    expect(await staged.submit()).toBe(false);
    expect(staged.failure).toBe("Jita already has ABC-123. Edit it on its row.");
    expect(staged.busy).toBe(false);
    expect(done).not.toHaveBeenCalled();
  });

  test("pressing the verb again clears the old error, and success ends the form", async () => {
    let refuse = true;
    const apply = vi.fn(() =>
      refuse ? Promise.reject(new Error("no")) : Promise.resolve(),
    );
    const { staged, done } = form(apply);
    await staged.submit();
    refuse = false;

    const pending = staged.submit();
    expect(staged.failure).toBeNull();
    expect(staged.busy).toBe(true);
    expect(await pending).toBe(true);
    expect(done).toHaveBeenCalledOnce();
  });

  test("the form ends once its verb no longer runs, and a failure to end isn't a refusal", async () => {
    const busyAtDone: boolean[] = [];
    const staged: StagedForm = new StagedForm(() => Promise.resolve(), {
      done: () => {
        busyAtDone.push(staged.busy);
        throw new Error("can't close");
      },
      cancel: vi.fn(),
    });

    await expect(staged.submit()).rejects.toThrow("can't close");
    expect(busyAtDone).toEqual([false]);
    expect(staged.failure).toBeNull();
  });

  test("the verb pressed while it runs does nothing more", async () => {
    let finish = () => {};
    const apply = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    const { staged } = form(apply);

    const first = staged.submit();
    expect(await staged.submit()).toBe(false);
    finish();
    expect(await first).toBe(true);
    expect(apply).toHaveBeenCalledOnce();
  });

  test("Esc doesn't cancel while the verb runs", async () => {
    const { staged, press, cancel } = form(() => new Promise(() => {}));
    void staged.submit();

    const event = await press("Escape", field("INPUT", ""));
    expect(cancel).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(true);
  });
});
