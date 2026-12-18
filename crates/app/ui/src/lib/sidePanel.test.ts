import { describe, expect, test, vi } from "vitest";
import { closesOnEsc, closesPanel, reportingRun, shownSystem } from "./sidePanel";

/** A key press as the panel reads it. */
function key(name: string, more: Partial<KeyboardEvent> = {}) {
  return {
    key: name,
    defaultPrevented: false,
    isComposing: false,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    ...more,
  };
}

describe("closesPanel", () => {
  test("Esc inside the panel closes it", () => {
    expect(closesPanel(key("Escape"))).toBe(true);
  });

  test("an Esc an inner layer handled doesn't", () => {
    expect(closesPanel(key("Escape", { defaultPrevented: true }))).toBe(false);
  });

  test("other keys, Esc with a modifier and Esc while composing text don't", () => {
    expect(closesPanel(key("Enter"))).toBe(false);
    expect(closesPanel(key("Escape", { shiftKey: true }))).toBe(false);
    expect(closesPanel(key("Escape", { isComposing: true }))).toBe(false);
  });
});

describe("shownSystem", () => {
  const present = [1, 2];

  test("the panel shows the selected system", () => {
    expect(shownSystem({ shown: 1, selected: 2, editing: false, present })).toBe(2);
    expect(shownSystem({ shown: 1, selected: null, editing: false, present })).toBe(null);
  });

  test("while a field is being edited, a jump leaves the panel where it is", () => {
    expect(shownSystem({ shown: 1, selected: 2, editing: true, present })).toBe(1);
  });

  test("a panel whose system has left the view holds nothing", () => {
    expect(shownSystem({ shown: 3, selected: 2, editing: true, present })).toBe(2);
  });
});

describe("closesOnEsc", () => {
  const press = (name: string, more: Partial<KeyboardEvent> = {}) => {
    const event = { ...key(name, more), preventDefault: () => (event.defaultPrevented = true) };
    return event;
  };

  test("Esc no inner layer handled closes the panel and is handled", () => {
    const onClose = vi.fn();
    const esc = press("Escape");
    closesOnEsc(onClose)(esc);
    expect(onClose).toHaveBeenCalledOnce();
    expect(esc.defaultPrevented).toBe(true);
  });

  test("an Esc a field handled, or another key, leaves it open", () => {
    const onClose = vi.fn();
    closesOnEsc(onClose)(press("Escape", { defaultPrevented: true }));
    closesOnEsc(onClose)(press("Enter"));
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("reportingRun", () => {
  test("says an edit worked", async () => {
    const onError = vi.fn();
    expect(await reportingRun(onError)(() => Promise.resolve())).toBe(true);
    expect(onError).not.toHaveBeenCalled();
  });

  test("reports a refused edit and says it didn't work", async () => {
    const onError = vi.fn();
    const refusal = new Error("refused");
    expect(await reportingRun(onError)(() => Promise.reject(refusal))).toBe(false);
    expect(onError).toHaveBeenCalledWith(refusal);
  });
});
