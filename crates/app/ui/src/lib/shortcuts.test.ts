import { expect, test } from "vitest";
import { markHandled, shortcutFires } from "./shortcuts";

/** A stand-in for the few DOM properties the filter reads. */
interface FakeElement {
  tagName: string;
  isContentEditable: boolean;
  open?: boolean;
  classList: { contains(name: string): boolean };
  parentElement: FakeElement | null;
}

function el(
  tagName: string,
  parent: FakeElement | null = null,
  { classes = [] as string[], contentEditable = false, open = false } = {},
): FakeElement {
  return {
    tagName,
    isContentEditable: contentEditable,
    open,
    classList: { contains: (name) => classes.includes(name) },
    parentElement: parent,
  };
}

const noModal = { querySelector: () => null };
const body = el("BODY");
const canvas = el("DIV", el("DIV", body, { classes: ["svelte-flow"] }));

function event(target: FakeElement | null, defaultPrevented = false) {
  return { target: target as unknown as EventTarget, defaultPrevented };
}

test("a shortcut on the canvas or the page fires", () => {
  expect(shortcutFires(event(canvas), noModal)).toBe(true);
  expect(shortcutFires(event(body), noModal)).toBe(true);
  expect(shortcutFires(event(null), noModal)).toBe(true);
});

test("a shortcut in a field is left to the field", () => {
  const panel = el("ASIDE", body);
  expect(shortcutFires(event(el("INPUT", panel)), noModal)).toBe(false);
  expect(shortcutFires(event(el("TEXTAREA", panel)), noModal)).toBe(false);
  expect(shortcutFires(event(el("SELECT", panel)), noModal)).toBe(false);
  const editable = el("DIV", panel, { contentEditable: true });
  const inEditable = el("SPAN", editable, { contentEditable: true });
  expect(shortcutFires(event(inEditable), noModal)).toBe(false);
});

test("a shortcut on or inside a .nokey element doesn't fire", () => {
  const nokey = el("DIV", body, { classes: ["nokey"] });
  expect(shortcutFires(event(nokey), noModal)).toBe(false);
  expect(shortcutFires(event(el("BUTTON", el("LI", nokey))), noModal)).toBe(false);
});

test("no shortcut fires while a modal dialog is open", () => {
  const dialog = el("DIALOG", body, { open: true });
  const modalOpen = { querySelector: () => dialog };
  expect(shortcutFires(event(el("BUTTON", dialog)), modalOpen)).toBe(false);
  expect(shortcutFires(event(dialog), modalOpen)).toBe(false);
  expect(shortcutFires(event(body), modalOpen)).toBe(false);
});

test("a key a layer has marked as handled doesn't fire a shortcut", () => {
  const key = {
    target: canvas as unknown as EventTarget,
    defaultPrevented: false,
    preventDefault() {
      this.defaultPrevented = true;
    },
  };
  markHandled(key);
  expect(shortcutFires(key, noModal)).toBe(false);
});
