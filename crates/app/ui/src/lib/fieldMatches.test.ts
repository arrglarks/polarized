import { describe, expect, test, vi } from "vitest";
import { FieldEdit } from "./fieldEdit.svelte";
import { FieldMatches, withMatches } from "./fieldMatches.svelte";
import { closesOnEsc } from "./sidePanel";

type M = { value: string };

/** A search whose answers the test hands out by hand. */
function controlledSearch() {
  const pending = new Map<string, (found: M[]) => void>();
  const find = (text: string) => new Promise<M[]>((resolve) => pending.set(text, resolve));
  return {
    find,
    /** Answers `text` with `values` and lets the field see the answer. */
    answer: async (text: string, values: string[]) => {
      pending.get(text)!(values.map((value) => ({ value })));
      await Promise.resolve();
      await Promise.resolve();
    },
  };
}

/** A key press; `handled` tells whether the matches marked it handled. */
function press(matches: FieldMatches<M>, key: string) {
  const event = {
    key,
    defaultPrevented: false,
    preventDefault: () => (event.defaultPrevented = true),
  };
  matches.keydown(event);
  return { handled: event.defaultPrevented };
}

/** Matches showing `values` for `text`. */
async function showing(text: string, values: string[]) {
  const search = controlledSearch();
  const take = vi.fn(async (_value: string) => {});
  const matches = new FieldMatches<M>(search.find, take);
  matches.type(text);
  await search.answer(text, values);
  return { search, take, matches };
}

describe("FieldMatches", () => {
  test("the list opens with the answer, and no match is active", async () => {
    const { matches } = await showing("n0", ["N062", "N110"]);
    expect(matches.expanded).toBe(true);
    expect(matches.found.map((m) => m.value)).toEqual(["N062", "N110"]);
    expect(matches.active).toBe(null);
  });

  test("Down makes the first match active, then Up and Down move, stopping at either end", async () => {
    const { matches } = await showing("n", ["N062", "N110", "N290"]);
    expect(press(matches, "ArrowDown").handled).toBe(true);
    expect(matches.active).toBe(0);
    press(matches, "ArrowDown");
    press(matches, "ArrowDown");
    press(matches, "ArrowDown");
    expect(matches.active).toBe(2);
    press(matches, "ArrowUp");
    press(matches, "ArrowUp");
    press(matches, "ArrowUp");
    expect(matches.active).toBe(0);
  });

  test("Up from the field makes the last match active", async () => {
    const { matches } = await showing("n", ["N062", "N110", "N290"]);
    expect(press(matches, "ArrowUp").handled).toBe(true);
    expect(matches.active).toBe(2);
  });

  test("arrows with no matches pass to the field", async () => {
    const { matches } = await showing("x9", []);
    expect(matches.expanded).toBe(false);
    expect(press(matches, "ArrowDown").handled).toBe(false);
  });

  test("Enter with no active match closes the list and leaves the commit to the field", async () => {
    const { matches, take } = await showing("n0", ["N062"]);
    expect(press(matches, "Enter").handled).toBe(false);
    expect(take).not.toHaveBeenCalled();
    expect(matches.expanded).toBe(false);
  });

  test("Down then Enter takes the first match, once", async () => {
    const { matches, take } = await showing("n", ["N062", "N110"]);
    press(matches, "ArrowDown");
    expect(press(matches, "Enter").handled).toBe(true);
    expect(take).toHaveBeenCalledTimes(1);
    expect(take).toHaveBeenCalledWith("N062");
    expect(matches.expanded).toBe(false);
  });

  test("Down, Down, Tab takes the second match and lets focus leave", async () => {
    const { matches, take } = await showing("n", ["N062", "N110"]);
    press(matches, "ArrowDown");
    press(matches, "ArrowDown");
    expect(press(matches, "Tab").handled).toBe(false);
    expect(take).toHaveBeenCalledTimes(1);
    expect(take).toHaveBeenCalledWith("N110");
    expect(matches.expanded).toBe(false);
  });

  test("Tab with no active match takes nothing", async () => {
    const { matches, take } = await showing("n", ["N062"]);
    expect(press(matches, "Tab").handled).toBe(false);
    expect(take).not.toHaveBeenCalled();
    expect(matches.expanded).toBe(false);
  });

  test("Esc with the list open closes it; with the list closed it passes to the field", async () => {
    const { matches } = await showing("n", ["N062"]);
    expect(press(matches, "Escape").handled).toBe(true);
    expect(matches.expanded).toBe(false);
    expect(press(matches, "Escape").handled).toBe(false);
  });

  test("Down reopens a list Esc closed", async () => {
    const { matches } = await showing("n", ["N062"]);
    press(matches, "Escape");
    expect(press(matches, "ArrowDown").handled).toBe(true);
    expect(matches.expanded).toBe(true);
    expect(matches.active).toBe(0);
  });

  test("a click takes that match, once", async () => {
    const { matches, take } = await showing("n", ["N062", "N110"]);
    await matches.pick(matches.found[1]);
    expect(take).toHaveBeenCalledTimes(1);
    expect(take).toHaveBeenCalledWith("N110");
    expect(matches.expanded).toBe(false);
  });

  test("typing clears the active match, and a newer answer replaces the list", async () => {
    const { matches, search } = await showing("n", ["N062", "N110"]);
    press(matches, "ArrowDown");
    matches.type("n1");
    expect(matches.active).toBe(null);
    await search.answer("n1", ["N110"]);
    expect(matches.found.map((m) => m.value)).toEqual(["N110"]);
  });

  test("an older answer arriving late is dropped", async () => {
    const search = controlledSearch();
    const matches = new FieldMatches<M>(search.find, vi.fn());
    matches.type("n");
    matches.type("n1");
    await search.answer("n1", ["N110"]);
    await search.answer("n", ["N062", "N110"]);
    expect(matches.found.map((m) => m.value)).toEqual(["N110"]);
  });

  test("Enter never takes a match from an older answer", async () => {
    const { matches, search, take } = await showing("n", ["N062", "N110"]);
    matches.type("n1");
    // The matches for "n" still show, but they don't answer "n1".
    press(matches, "ArrowDown");
    expect(press(matches, "Enter").handled).toBe(true);
    expect(take).not.toHaveBeenCalled();
    await search.answer("n1", ["N110"]);
    press(matches, "ArrowDown");
    press(matches, "Enter");
    expect(take).toHaveBeenCalledWith("N110");
  });

  test("blank text asks nothing and closes the list", async () => {
    const { matches } = await showing("n", ["N062"]);
    matches.type("  ");
    expect(matches.expanded).toBe(false);
  });

  test("closing the list clears the active match", async () => {
    const { matches } = await showing("n", ["N062", "N110"]);
    press(matches, "ArrowDown");
    matches.close();
    expect(matches.active).toBe(null);
    expect(matches.expanded).toBe(false);
  });

  test("arrows never bring back matches for text no longer in the field", async () => {
    const search = controlledSearch();
    let text = "n0";
    const take = vi.fn(async (_value: string) => {});
    const matches = new FieldMatches<M>(search.find, take, () => text);
    matches.type("n0");
    await search.answer("n0", ["N062"]);
    press(matches, "Escape");
    // Esc again reverts the field to its old value, with no typing.
    text = "H296";
    expect(press(matches, "ArrowDown").handled).toBe(false);
    expect(matches.expanded).toBe(false);
    expect(press(matches, "Enter").handled).toBe(false);
    expect(take).not.toHaveBeenCalled();
  });

  test("Esc closes the list, then puts the old value back, then closes the panel", async () => {
    const search = controlledSearch();
    const write = vi.fn(async (_value: string) => {});
    const field = new FieldEdit("N062", write);
    const matches = new FieldMatches<M>(search.find, (v) => field.replace(v), () => field.draft);
    const keydown = withMatches(matches, field.keydown);
    const closePanel = vi.fn();
    const panel = closesOnEsc(closePanel);
    /** Esc in the field, bubbling to the panel. */
    const esc = async () => {
      const event = Object.assign(new Event("keydown", { cancelable: true }), {
        key: "Escape",
        isComposing: false,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
      }) as unknown as KeyboardEvent;
      keydown(event);
      await Promise.resolve();
      panel(event);
    };
    field.draft = "N1";
    matches.type("N1");
    await search.answer("N1", ["N110"]);

    await esc();
    expect(matches.expanded).toBe(false);
    expect(field.draft).toBe("N1");
    expect(closePanel).not.toHaveBeenCalled();

    await esc();
    expect(field.draft).toBe("N062");
    expect(closePanel).not.toHaveBeenCalled();

    await esc();
    expect(closePanel).toHaveBeenCalledOnce();
    expect(write).not.toHaveBeenCalled();
  });

  test("Down, Down, Tab, then leaving the field writes the second match once", async () => {
    const search = controlledSearch();
    const write = vi.fn(async (_value: string) => {});
    const field = new FieldEdit("", write);
    const matches = new FieldMatches<M>(search.find, (v) => field.replace(v), () => field.draft);
    field.draft = "N";
    matches.type("N");
    await search.answer("N", ["N062", "N110"]);
    press(matches, "ArrowDown");
    press(matches, "ArrowDown");
    press(matches, "Tab");
    await field.commit();
    expect(write).toHaveBeenCalledExactlyOnceWith("N110");
  });
});
