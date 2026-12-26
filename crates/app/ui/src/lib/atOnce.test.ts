import { describe, expect, test, vi } from "vitest";
import { changeAtOnce, switchAsAnswered, switchAtOnce } from "./atOnce";

describe("changeAtOnce", () => {
  test("an accepted change writes once and leaves the control on the choice", async () => {
    const select = { value: "ABC-123" };
    const write = vi.fn(() => Promise.resolve());
    const onError = vi.fn();

    const done = await changeAtOnce(select, () => "", write, onError);

    expect(done).toBe(true);
    expect(write).toHaveBeenCalledOnce();
    expect(onError).not.toHaveBeenCalled();
    expect(select.value).toBe("ABC-123");
  });

  test("a refused change shows why and puts the control back on the pushed value", async () => {
    const select = { value: "XYZ-999" };
    const refusal = { kind: "Map", message: "XYZ-999 isn't in Jita" };
    const onError = vi.fn();

    const done = await changeAtOnce(select, () => "ABC-123", () => Promise.reject(refusal), onError);

    expect(done).toBe(false);
    expect(onError).toHaveBeenCalledExactlyOnceWith(refusal);
    expect(select.value).toBe("ABC-123");
  });

  test("a refused change goes back to a value pushed while it ran, not the one before", async () => {
    const select = { value: "XYZ-999" };
    let pushed = "";
    const write = () => {
      pushed = "DEF-456";
      return Promise.reject(new Error("refused"));
    };

    await changeAtOnce(select, () => pushed, write, vi.fn());

    expect(select.value).toBe("DEF-456");
  });
});

describe("switchAtOnce", () => {
  test("a refused switch shows why and puts the checkbox back on the pushed state", async () => {
    const checkbox = { checked: true };
    const refusal = { kind: "Map", message: "The map hasn't arrived" };
    const onError = vi.fn();

    const done = await switchAtOnce(checkbox, () => false, () => Promise.reject(refusal), onError);

    expect(done).toBe(false);
    expect(onError).toHaveBeenCalledExactlyOnceWith(refusal);
    expect(checkbox.checked).toBe(false);
  });

  test("an accepted switch leaves the checkbox as it was set", async () => {
    const checkbox = { checked: true };
    const done = await switchAtOnce(checkbox, () => false, () => Promise.resolve(), vi.fn());
    expect(done).toBe(true);
    expect(checkbox.checked).toBe(true);
  });
});

/** F3 of #541: ticking can ask the user something first. */
describe("switchAsAnswered", () => {
  test("a switch that was cancelled goes back, with nothing to show", async () => {
    const checkbox = { checked: true };
    const onError = vi.fn();

    await switchAsAnswered(checkbox, () => false, () => Promise.resolve(false), onError);

    expect(checkbox.checked).toBe(false);
    expect(onError).not.toHaveBeenCalled();
  });

  test("a switch that was made stays, whether or not it has been pushed yet", async () => {
    const checkbox = { checked: true };
    await switchAsAnswered(checkbox, () => false, () => Promise.resolve(true), vi.fn());
    expect(checkbox.checked).toBe(true);
  });

  test("a refused switch shows why and goes back to the pushed state", async () => {
    const checkbox = { checked: true };
    const refusal = { kind: "InvalidArgument", message: "/tmp has no chat logs." };
    const onError = vi.fn();

    await switchAsAnswered(checkbox, () => false, () => Promise.reject(refusal), onError);

    expect(onError).toHaveBeenCalledExactlyOnceWith(refusal);
    expect(checkbox.checked).toBe(false);
  });
});
