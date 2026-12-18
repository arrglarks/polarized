import { describe, expect, test, vi } from "vitest";
import { Disclosure } from "./disclosure.svelte";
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
});
