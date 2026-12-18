import { describe, expect, test, vi } from "vitest";
import { changeAtOnce } from "./atOnce";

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
