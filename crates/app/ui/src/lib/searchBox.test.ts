import { describe, expect, test, vi } from "vitest";
import { SearchBox } from "./searchBox.svelte";

/** A search whose answers the test hands out by hand. */
function controlledSearch() {
  const pending = new Map<string, (hits: string[]) => void>();
  const find = (query: string) =>
    new Promise<string[]>((resolve) => pending.set(query, resolve));
  return {
    find,
    /** Answers `query` and lets the box see the answer. */
    answer: async (query: string, hits: string[]) => {
      pending.get(query)!(hits);
      await Promise.resolve();
      await Promise.resolve();
    },
  };
}

/** A key press; `handled` tells whether the box marked it handled. */
function press(box: SearchBox<string>, key: string) {
  const event = { key, defaultPrevented: false, preventDefault: () => (event.defaultPrevented = true) };
  box.keydown(event);
  return { handled: event.defaultPrevented };
}

function setup() {
  const search = controlledSearch();
  const onPick = vi.fn();
  const box = new SearchBox<string>(search.find, onPick);
  return { search, onPick, box };
}

/** A box showing `hits` for `query`. */
async function showing(query: string, hits: string[]) {
  const s = setup();
  s.box.type(query);
  await s.search.answer(query, hits);
  return s;
}

describe("SearchBox", () => {
  test("the first hit is active once the answer arrives", async () => {
    const { box } = await showing("j", ["Jita", "Jitaw", "Juunigaishi"]);
    expect(box.hits).toEqual(["Jita", "Jitaw", "Juunigaishi"]);
    expect(box.expanded).toBe(true);
    expect(box.active).toBe(0);
  });

  test("Down and Up move the active hit, stopping at either end", async () => {
    const { box } = await showing("j", ["Jita", "Jitaw", "Juunigaishi"]);
    expect(press(box, "ArrowDown").handled).toBe(true);
    expect(box.active).toBe(1);
    press(box, "ArrowDown");
    press(box, "ArrowDown");
    expect(box.active).toBe(2);
    press(box, "ArrowUp");
    expect(box.active).toBe(1);
    press(box, "ArrowUp");
    press(box, "ArrowUp");
    expect(box.active).toBe(0);
  });

  test("Enter commits the active hit, and the text clears", async () => {
    const { box, onPick } = await showing("j", ["Jita", "Jitaw"]);
    press(box, "ArrowDown");
    expect(press(box, "Enter").handled).toBe(true);
    expect(onPick).toHaveBeenCalledWith("Jitaw");
    expect(box.query).toBe("");
    expect(box.expanded).toBe(false);
  });

  test("Enter does nothing while a newer search is pending", async () => {
    const { box, onPick, search } = await showing("ji", ["Jita", "Jitaw"]);
    box.type("jitaw");
    // The hits for "ji" still show, but they don't answer "jitaw".
    expect(box.hits).toEqual(["Jita", "Jitaw"]);
    press(box, "Enter");
    expect(onPick).not.toHaveBeenCalled();
    await search.answer("jitaw", ["Jitaw"]);
    press(box, "Enter");
    expect(onPick).toHaveBeenCalledWith("Jitaw");
  });

  test("Esc closes the list, then clears the text, then passes up", async () => {
    const { box } = await showing("jita", ["Jita"]);
    expect(press(box, "Escape").handled).toBe(true);
    expect(box.expanded).toBe(false);
    expect(box.query).toBe("jita");
    expect(press(box, "Escape").handled).toBe(true);
    expect(box.query).toBe("");
    expect(press(box, "Escape").handled).toBe(false);
  });

  test("with no hits, the first Esc clears the text", async () => {
    const { box } = await showing("zzz", []);
    expect(press(box, "Escape").handled).toBe(true);
    expect(box.query).toBe("");
  });

  test("a search answering after Esc cleared the text brings no hits back", async () => {
    const { box, search } = setup();
    box.type("jita");
    press(box, "Escape");
    await search.answer("jita", ["Jita"]);
    expect(box.hits).toEqual([]);
    expect(box.expanded).toBe(false);
  });

  test("Enter does nothing once Esc has closed the list", async () => {
    const { box, onPick } = await showing("jita", ["Jita"]);
    press(box, "Escape");
    press(box, "Enter");
    expect(onPick).not.toHaveBeenCalled();
  });

  test("Down opens a closed list without moving the active hit", async () => {
    const { box } = await showing("j", ["Jita", "Jitaw"]);
    box.close();
    press(box, "ArrowDown");
    expect(box.expanded).toBe(true);
    expect(box.active).toBe(0);
  });

  test("Enter does nothing with no hits", async () => {
    const { box, onPick } = await showing("zzz", []);
    press(box, "Enter");
    expect(onPick).not.toHaveBeenCalled();
  });
});
