import { describe, expect, test, vi } from "vitest";
import { ActionArgument } from "./actionArgument.svelte";

const keep = async () => {};

/** A key press; `handled` tells whether the argument marked it handled. */
function press(arg: ActionArgument<string>, key: string) {
  const event = { key, defaultPrevented: false, preventDefault: () => (event.defaultPrevented = true) };
  arg.keydown(event);
  return { handled: event.defaultPrevented };
}

describe("ActionArgument", () => {
  test("keeps the chosen argument while its options stay the same", () => {
    const options = ["ABC-123", "XYZ-777"];
    const arg = new ActionArgument<string | null>({ empty: null, options: () => options, action: keep });
    arg.value = "XYZ-777";
    expect(arg.value).toBe("XYZ-777");
  });

  test("clears the chosen argument when its options change", () => {
    let options = ["ABC-123", "XYZ-777"];
    const arg = new ActionArgument<string | null>({ empty: null, options: () => options, action: keep });
    arg.value = "XYZ-777";
    options = ["ABC-123", "XYZ-777", "QQQ-111"];
    expect(arg.value).toBeNull();
  });

  test("pressing the action runs it with the argument and clears the argument once it succeeds", async () => {
    let done!: () => void;
    const action = vi.fn((_: string) => new Promise<void>((resolve) => (done = resolve)));
    const arg = new ActionArgument({ empty: "", action });
    arg.value = "Hole Dwellers";

    const pressed = arg.press();
    expect(action).toHaveBeenCalledWith("Hole Dwellers");
    expect(arg.busy).toBe(true);
    done();
    await pressed;

    expect(arg.busy).toBe(false);
    expect(arg.value).toBe("");
  });

  test("a failed action keeps the argument and says why", async () => {
    const arg = new ActionArgument({
      empty: "",
      action: () => Promise.reject({ kind: "NotFound", message: "No corp or alliance is called that." }),
    });
    arg.value = "Nobody";
    await arg.press();

    expect(arg.value).toBe("Nobody");
    expect(arg.failure).toBe("No corp or alliance is called that.");
    expect(arg.busy).toBe(false);
  });

  test("changing the argument drops the last failure", async () => {
    const arg = new ActionArgument({ empty: "", action: () => Promise.reject(new Error("no")) });
    arg.value = "Nobody";
    await arg.press();
    arg.value = "Nobody else";
    expect(arg.failure).toBeNull();
  });

  test("the action doesn't run with nothing chosen, or while it is running", async () => {
    const action = vi.fn(() => new Promise<void>(() => {}));
    const arg = new ActionArgument({ empty: "", action });
    void arg.press();
    arg.value = "Holes";
    void arg.press();
    void arg.press();
    expect(action).toHaveBeenCalledTimes(1);
  });

  test("Enter in the argument's box presses the action", () => {
    const action = vi.fn(async (_: string) => {});
    const arg = new ActionArgument({ empty: "", action });
    arg.value = "Holes";
    expect(press(arg, "Enter").handled).toBe(true);
    expect(action).toHaveBeenCalledWith("Holes");
  });

  test("Esc clears what was typed, then passes up", () => {
    const arg = new ActionArgument({ empty: "", action: keep });
    arg.value = "Hol";
    expect(press(arg, "Escape").handled).toBe(true);
    expect(arg.value).toBe("");
    expect(press(arg, "Escape").handled).toBe(false);
  });

  test("a box of spaces doesn't press the action, but Esc still clears it first", () => {
    const action = vi.fn(async (_: string) => {});
    const arg = new ActionArgument({ empty: "", action, isEmpty: (v: string) => v.trim() === "" });
    arg.value = "  ";
    press(arg, "Enter");
    expect(action).not.toHaveBeenCalled();
    expect(press(arg, "Escape").handled).toBe(true);
    expect(arg.value).toBe("");
  });

  test("other keys pass", () => {
    const arg = new ActionArgument({ empty: "", action: keep });
    arg.value = "Hol";
    expect(press(arg, "e").handled).toBe(false);
  });
});
