import { describe, expect, test } from "vitest";
import {
  FocusFallback,
  fallbackTarget,
  firstOf,
  focusOnceShown,
  nearestContainer,
  type FocusPage,
} from "./focusFallback";

/** A stand-in for the few DOM properties the fallback reads. */
interface FakeElement {
  name: string;
  isConnected: boolean;
  children: FakeElement[];
  focus(): void;
  contains(other: unknown): boolean;
}

function el(name: string, page?: FakePage, ...children: FakeElement[]): FakeElement {
  const element: FakeElement = {
    name,
    isConnected: true,
    children,
    focus() {
      if (page) page.activeElement = element;
    },
    contains(other) {
      return other === element || children.some((c) => c.contains(other));
    },
  };
  return element;
}

type FakePage = { activeElement: FakeElement | null; body: FakeElement } & FocusPage;

function page(): FakePage {
  const body = el("body");
  const p = { activeElement: body, body } as FakePage;
  return p;
}

function gone(element: FakeElement) {
  element.isConnected = false;
}

describe("fallbackTarget follows rule 21's order", () => {
  const all = () => ({
    next: el("next"),
    previous: el("previous"),
    container: el("container"),
    opener: el("opener"),
    openerContainer: el("opener's container"),
  });

  test("the next item comes first", () => {
    const places = all();
    expect(fallbackTarget(places)).toBe(places.next);
  });

  test("then the previous item", () => {
    const places = all();
    gone(places.next);
    expect(fallbackTarget(places)).toBe(places.previous);
  });

  test("then the list's container or heading", () => {
    const places = all();
    gone(places.next);
    gone(places.previous);
    expect(fallbackTarget(places)).toBe(places.container);
  });

  test("then the control that opened the surface", () => {
    const places = all();
    gone(places.next);
    gone(places.previous);
    gone(places.container);
    expect(fallbackTarget(places)).toBe(places.opener);
  });

  test("then the opener's nearest surviving container", () => {
    const places = all();
    gone(places.next);
    gone(places.previous);
    gone(places.container);
    gone(places.opener);
    expect(fallbackTarget(places)).toBe(places.openerContainer);
  });

  test("places that were never there are skipped", () => {
    const canvas = el("canvas");
    expect(fallbackTarget({ next: null, openerContainer: canvas })).toBe(canvas);
  });

  test("with nowhere left it gives nothing", () => {
    const places = { next: el("next") };
    gone(places.next);
    expect(fallbackTarget(places)).toBeUndefined();
  });
});

describe("FocusFallback", () => {
  test("when the focused item disappears, focus goes to the fallback", () => {
    const p = page();
    const button = el("claim", p);
    const item = el("prompt", p, button);
    const next = el("next prompt", p);
    const fallback = new FocusFallback(p);
    button.focus();

    fallback.leaving(item, { next });
    gone(item);
    p.activeElement = p.body;
    fallback.settle();

    expect(p.activeElement).toBe(next);
  });

  test("while the item is still there, nothing moves and the plan waits", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const fallback = new FocusFallback(p);
    item.focus();

    fallback.leaving(item, { next });
    fallback.settle();
    expect(p.activeElement).toBe(item);

    gone(item);
    p.activeElement = p.body;
    fallback.settle();
    expect(p.activeElement).toBe(next);
  });

  test("an item that didn't have focus moves nothing when it goes", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const fallback = new FocusFallback(p);

    fallback.leaving(item, { next });
    gone(item);
    fallback.settle();

    expect(p.activeElement).toBe(p.body);
  });

  test("a pointer press in the item counts as focus there, as WebKit leaves focus on body", () => {
    const p = page();
    const verb = el("verb", p);
    const item = el("question", p, verb);
    const toggle = el("toggle", p);
    let pressed: unknown = null;
    const fallback = new FocusFallback(p, () => pressed);

    pressed = verb;
    fallback.leaving(item, { opener: toggle });
    gone(item);
    fallback.settle();

    expect(p.activeElement).toBe(toggle);
  });

  test("a press in the item moves nothing if focus is somewhere else", () => {
    const p = page();
    const verb = el("verb", p);
    const item = el("question", p, verb);
    const toggle = el("toggle", p);
    const field = el("a field", p);
    let pressed: unknown = null;
    const fallback = new FocusFallback(p, () => pressed);
    field.focus();

    pressed = verb;
    fallback.leaving(item, { opener: toggle });
    gone(item);
    fallback.settle();

    expect(p.activeElement).toBe(field);
  });

  test("a press outside the item, with focus on body, moves nothing", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const elsewhere = el("elsewhere", p);
    const fallback = new FocusFallback(p, () => elsewhere);

    fallback.leaving(item, { next });
    gone(item);
    fallback.settle();

    expect(p.activeElement).toBe(p.body);
  });

  test("focus the user has moved elsewhere meanwhile is left alone", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const field = el("a field", p);
    const fallback = new FocusFallback(p);
    item.focus();

    fallback.leaving(item, { next });
    field.focus();
    gone(item);
    fallback.settle();

    expect(p.activeElement).toBe(field);
  });

  test("a cancelled plan moves nothing, as when the action failed", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const fallback = new FocusFallback(p);
    item.focus();

    fallback.leaving(item, { next });
    fallback.cancel();
    gone(item);
    p.activeElement = p.body;
    fallback.settle();

    expect(p.activeElement).toBe(p.body);
  });

  test("a plan is used once", () => {
    const p = page();
    const item = el("prompt", p);
    const next = el("next prompt", p);
    const fallback = new FocusFallback(p);
    item.focus();
    fallback.leaving(item, { next });
    gone(item);
    p.activeElement = p.body;
    fallback.settle();

    p.activeElement = p.body;
    fallback.settle();

    expect(p.activeElement).toBe(p.body);
  });
});

describe("nearestContainer", () => {
  /** An element in a tree; `takesFocus` as if it had a tabindex. */
  type Node = {
    isConnected: boolean;
    parentElement: Node | null;
    focused: boolean;
    hasAttribute(name: string): boolean;
    focus(): void;
  };
  function node(parentElement: Node | null, takesFocus: boolean): Node {
    const n: Node = {
      isConnected: true,
      parentElement,
      focused: false,
      hasAttribute: (name) => name === "tabindex" && takesFocus,
      focus: () => (n.focused = true),
    };
    return n;
  }

  test("is the opener's nearest ancestor that takes focus", () => {
    const canvas = node(null, true);
    const panel = node(canvas, true);
    const row = node(panel, false);
    const button = node(row, false);
    const container = nearestContainer(button);

    expect(container.isConnected).toBe(true);
    container.focus();
    expect(panel.focused).toBe(true);
  });

  test("skips a container that has gone since", () => {
    const canvas = node(null, true);
    const panel = node(canvas, true);
    const button = node(panel, false);
    const container = nearestContainer(button);

    panel.isConnected = false;
    button.isConnected = false;
    container.focus();
    expect(canvas.focused).toBe(true);
  });

  test("with every container gone it isn't there", () => {
    const panel = node(null, true);
    const button = node(panel, false);
    const container = nearestContainer(button);

    panel.isConnected = false;
    expect(container.isConnected).toBe(false);
  });
});

describe("focusOnceShown", () => {
  /** Runs queued frames one at a time. */
  function frames() {
    const queue: (() => void)[] = [];
    return {
      frame: (run: () => void) => void queue.push(run),
      next() {
        queue.shift()?.();
      },
      get pending() {
        return queue.length;
      },
    };
  }

  /** An element that takes focus only once shown, as a Svelte Flow card isn't until measured. */
  function hidden(p: FakePage) {
    const element = el("card", p);
    let shown = false;
    element.focus = () => {
      if (shown) p.activeElement = element;
    };
    return { element, show: () => (shown = true) };
  }

  test("focuses an element as soon as it is there and can take focus", () => {
    const p = page();
    const f = frames();
    const card = hidden(p);
    let found: FakeElement | null = null;
    focusOnceShown(() => found, p, f.frame);
    f.next();
    found = card.element;
    f.next();
    card.show();
    f.next();
    expect(p.activeElement).toBe(card.element);
    expect(f.pending).toBe(0);
  });

  test("gives up after a while, so an element that never comes leaves no loop", () => {
    const p = page();
    const f = frames();
    focusOnceShown(() => null, p, f.frame, 3);
    f.next();
    f.next();
    f.next();
    expect(f.pending).toBe(0);
    expect(p.activeElement).toBe(p.body);
  });

  test("stops once the user has moved focus somewhere", () => {
    const p = page();
    const f = frames();
    const card = hidden(p);
    const field = el("field", p);
    focusOnceShown(() => card.element, p, f.frame);
    f.next();
    field.focus();
    card.show();
    f.next();
    expect(p.activeElement).toBe(field);
  });
});

describe("firstOf", () => {
  test("focuses the first place on the page when focused, read then, not before", () => {
    const p = page();
    const panel = el("panel", p);
    const card = el("card", p);
    let found: FakeElement | null = null;
    const place = firstOf(() => found, () => panel, () => card);

    panel.isConnected = false;
    expect(place.isConnected).toBe(true);
    place.focus();
    expect(p.activeElement).toBe(card);

    found = el("later", p);
    place.focus();
    expect(p.activeElement).toBe(found);
  });

  test("is gone once every place is", () => {
    const panel = el("panel");
    const place = firstOf(() => panel, () => null);
    panel.isConnected = false;
    expect(place.isConnected).toBe(false);
  });
});
