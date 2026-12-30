import { expect, test, vi } from "vitest";
import { mapLayout, notificationCorner, panelSide, treeDirection } from "./arrangement";
import { Choice, type ChoiceSetting } from "./choice.svelte";
import type { UiStorage } from "./uiStorage";
import { viewports } from "./viewports";

const SIZE: ChoiceSetting<"small" | "big"> = {
  key: "polarized.test",
  label: "Size",
  options: [
    { value: "small", label: "Small" },
    { value: "big", label: "Big" },
  ],
  initial: "small",
};

function memory(saved?: string): UiStorage {
  const items = new Map<string, string>();
  if (saved !== undefined) items.set(SIZE.key, saved);
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

test("each setting starts as the map view always was", () => {
  expect(panelSide.value).toBe("right");
  expect(notificationCorner.value).toBe("bottom-right");
  expect(mapLayout.value).toBe("tree");
  expect(treeDirection.value).toBe("left-to-right");
});

test("each setting has its own options, and is saved apart from the others", () => {
  const labels = (c: { setting: { options: readonly { label: string }[] } }) =>
    c.setting.options.map((o) => o.label);
  expect(labels(panelSide)).toEqual(["Left", "Right"]);
  expect(labels(notificationCorner)).toEqual([
    "Top left",
    "Top right",
    "Bottom left",
    "Bottom right",
  ]);
  expect(labels(mapLayout)).toEqual(["Tree", "Web"]);
  expect(labels(treeDirection)).toEqual(["Left to right", "Top to bottom"]);
  const keys = [panelSide, notificationCorner, mapLayout, treeDirection].map((c) => c.setting.key);
  expect(new Set(keys).size).toBe(4);
});

test("what is picked applies at once and is remembered", () => {
  const storage = memory();
  const choice = new Choice(SIZE, { storage });
  choice.pick("big");
  expect(choice.value).toBe("big");
  expect(new Choice(SIZE, { storage }).value).toBe("big");
});

test("a missing or invalid saved value gives the default", () => {
  expect(new Choice(SIZE, { storage: memory() }).value).toBe("small");
  for (const junk of ["", "BIG", "huge", "null", "toString"]) {
    expect(new Choice(SIZE, { storage: memory(junk) }).value, junk).toBe("small");
  }
});

test("storage that is missing or throws leaves the choice for the session", () => {
  const broken: UiStorage = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  for (const storage of [null, broken]) {
    const choice = new Choice(SIZE, { storage });
    expect(choice.value).toBe("small");
    choice.pick("big");
    expect(choice.value).toBe("big");
  }
});

test("only a change counts as one", () => {
  const changed = vi.fn();
  const choice = new Choice(SIZE, { storage: memory(), onChange: changed });
  choice.pick("small");
  expect(changed).not.toHaveBeenCalled();
  choice.pick("big");
  expect(changed).toHaveBeenCalledOnce();
});

test("changing the layout or the tree direction has every map fitted again; the others leave them be", () => {
  const remember = () => viewports.remember("a", { x: 1, y: 2, zoom: 1 });
  remember();
  panelSide.pick("left");
  notificationCorner.pick("top-left");
  expect(viewports.get("a")).toBeDefined();
  treeDirection.pick("top-to-bottom");
  expect(viewports.get("a")).toBeUndefined();
  for (const layout of ["web", "tree"] as const) {
    remember();
    mapLayout.pick(layout);
    expect(viewports.get("a"), layout).toBeUndefined();
  }
  expect(treeDirection.value).toBe("top-to-bottom");
});
