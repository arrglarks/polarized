import { describe, expect, test, vi } from "vitest";
import { Disclosure, MENU_TOGGLE } from "./disclosure.svelte";
import { OnlyOne } from "./onlyOne";

/** A toggle stand-in that records whether it got focus. */
function toggle() {
  return { isConnected: true, focus: vi.fn() };
}

/** A keydown that records whether a layer marked it handled. */
function key(key: string, defaultPrevented = false) {
  const event = {
    key,
    defaultPrevented,
    preventDefault: () => (event.defaultPrevented = true),
  };
  return event;
}

/** The menu's element: it contains `inside` only. */
const root = { contains: (node: unknown) => node === "inside" };

describe("Disclosure", () => {
  test("a click on the toggle opens the menu, and a second closes it", () => {
    const menu = new Disclosure(new OnlyOne());
    menu.toggle();
    expect(menu.open).toBe(true);
    menu.toggle();
    expect(menu.open).toBe(false);
  });

  test("opening one menu closes any other", () => {
    const window = new OnlyOne();
    const map = new Disclosure(window);
    const peers = new Disclosure(window);
    map.toggle();
    peers.toggle();
    expect(map.open).toBe(false);
    expect(peers.open).toBe(true);
  });

  test("Esc inside the open menu closes it, puts focus on the toggle and is handled", () => {
    const menu = new Disclosure(new OnlyOne());
    const button = toggle();
    menu.toggle();
    const esc = key("Escape");
    menu.keydown(esc, button);
    expect(menu.open).toBe(false);
    expect(button.focus).toHaveBeenCalledOnce();
    expect(esc.defaultPrevented).toBe(true);
  });

  test("an Esc an inner layer has handled leaves the menu open", () => {
    const menu = new Disclosure(new OnlyOne());
    const button = toggle();
    menu.toggle();
    menu.keydown(key("Escape", true), button);
    expect(menu.open).toBe(true);
    expect(button.focus).not.toHaveBeenCalled();
  });

  test("Esc in a closed menu passes up", () => {
    const menu = new Disclosure(new OnlyOne());
    const esc = key("Escape");
    menu.keydown(esc, toggle());
    expect(esc.defaultPrevented).toBe(false);
  });

  test("a click outside closes it, and a click inside doesn't", () => {
    const menu = new Disclosure(new OnlyOne());
    menu.toggle();
    menu.pointerdown("inside", root);
    expect(menu.open).toBe(true);
    menu.pointerdown("outside", root);
    expect(menu.open).toBe(false);
  });

  test("a click outside leaves it open while something in it holds it, as a removal question", () => {
    // The map shows the question's preview: looking at it, or panning,
    // neither confirms nor cancels the question.
    const menu = new Disclosure(new OnlyOne());
    menu.toggle();
    menu.pointerdown("outside", root, true);
    expect(menu.open).toBe(true);
    menu.pointerdown("outside", root, false);
    expect(menu.open).toBe(false);
  });

  test("a press on another menu's toggle is left to its click, which opens that menu instead", () => {
    // Closing on the press could move that toggle (Leads to on the next
    // signature row) from under the pointer before the click lands.
    const window = new OnlyOne();
    const above = new Disclosure(window);
    const below = new Disclosure(window);
    above.toggle();
    const belowToggle = { closest: (selector: string) => (selector === MENU_TOGGLE ? {} : null) };
    above.pointerdown(belowToggle, root);
    expect(above.open).toBe(true);
    below.toggle();
    expect(above.open).toBe(false);
    expect(below.open).toBe(true);
  });

  test("closing it first runs what is open in it: commits a field, cancels a question", () => {
    const menu = new Disclosure(new OnlyOne());
    const commit = vi.fn();
    const cancel = vi.fn();
    menu.onClosing(commit);
    const stop = menu.onClosing(cancel);
    menu.toggle();
    menu.close();
    expect(commit).toHaveBeenCalledOnce();
    expect(cancel).toHaveBeenCalledOnce();

    stop();
    menu.toggle();
    menu.close();
    expect(cancel).toHaveBeenCalledOnce();
  });

  test("closed by another menu opening, it still runs what is open in it", () => {
    const window = new OnlyOne();
    const map = new Disclosure(window);
    const commit = vi.fn();
    map.onClosing(commit);
    map.toggle();
    new Disclosure(window).toggle();
    expect(commit).toHaveBeenCalledOnce();
  });
  test("a field whose commit fails on closing keeps the menu open with its error", async () => {
    const window = new OnlyOne();
    const menu = new Disclosure(window);
    menu.onClosing(() => Promise.resolve(false));
    menu.toggle();
    menu.close();
    await Promise.resolve();
    await Promise.resolve();
    expect(menu.open).toBe(true);
  });

  test("a field whose commit succeeds on closing lets the menu close once it lands", async () => {
    const menu = new Disclosure(new OnlyOne());
    let land!: (ok: boolean) => void;
    menu.onClosing(() => new Promise<boolean>((r) => (land = r)));
    menu.toggle();
    menu.close();
    menu.close(); // a second close while the commit runs waits for the same one
    land(true);
    await vi.waitFor(() => expect(menu.open).toBe(false));
  });

  test("a menu kept open by a failed commit still counts as the open one", async () => {
    const window = new OnlyOne();
    const map = new Disclosure(window);
    map.onClosing(() => Promise.resolve(false));
    map.toggle();
    map.close();
    await vi.waitFor(() => expect(map.open).toBe(true));
    const peers = new Disclosure(window);
    peers.toggle();
    // Opening Peers asks Map to close again: its commit fails again, so it stays.
    await Promise.resolve();
    await Promise.resolve();
    expect(map.open).toBe(true);
  });

  test("a menu whose field refuses to close keeps another from opening: never two open", async () => {
    const window = new OnlyOne();
    const map = new Disclosure(window);
    map.onClosing(() => Promise.resolve(false));
    map.toggle();
    const peers = new Disclosure(window);
    peers.toggle();
    await vi.waitFor(() => expect(map.open).toBe(true));
    await Promise.resolve();
    expect(peers.open).toBe(false);
    // A third menu can't open past it either.
    const characters = new Disclosure(window);
    characters.toggle();
    await Promise.resolve();
    await Promise.resolve();
    expect(map.open).toBe(true);
    expect(characters.open).toBe(false);
  });

  test("another menu opens once the first one's field commit lands", async () => {
    const window = new OnlyOne();
    const map = new Disclosure(window);
    let land!: (ok: boolean) => void;
    map.onClosing(() => new Promise<boolean>((r) => (land = r)));
    map.toggle();
    const peers = new Disclosure(window);
    const characters = new Disclosure(window);
    peers.toggle();
    characters.toggle(); // the newest wins while the commit runs
    expect(peers.open).toBe(false);
    land(true);
    await vi.waitFor(() => expect(characters.open).toBe(true));
    expect(map.open).toBe(false);
    expect(peers.open).toBe(false);
    // Characters is now the open one: opening Peers closes it.
    peers.toggle();
    expect(characters.open).toBe(false);
    expect(peers.open).toBe(true);
  });
});
