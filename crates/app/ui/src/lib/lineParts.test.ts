import { expect, test, vi } from "vitest";
import type { UiStorage } from "./uiStorage";

/** The settings as they are once the app has started with `storage`. */
async function started(storage: UiStorage | undefined) {
  vi.stubGlobal("localStorage", storage);
  vi.resetModules();
  const settings = await import("./lineParts");
  vi.unstubAllGlobals();
  return settings;
}

function memory(): UiStorage {
  const items = new Map<string, string>();
  return { getItem: (k) => items.get(k) ?? null, setItem: (k, v) => void items.set(k, v) };
}

const ALL = { signature: true, size: true, timeLeft: true, mass: true };

test("every part shows at first, each with its own name", async () => {
  const { lineParts, shownParts } = await started(memory());
  expect(shownParts()).toEqual(ALL);
  expect(Object.values(lineParts).map((c) => c.setting.label)).toEqual(["Signature", "Size", "Time left", "Mass"]);
});

test("each part is switched on its own, and stays as it is after a restart", async () => {
  const storage = memory();
  const { lineParts, shownParts } = await started(storage);
  lineParts.signature.pick("off");
  lineParts.mass.pick("off");
  const now = { ...ALL, signature: false, mass: false };
  expect(shownParts()).toEqual(now);
  expect((await started(storage)).shownParts()).toEqual(now);

  lineParts.mass.pick("on");
  expect((await started(storage)).shownParts()).toEqual({ ...ALL, signature: false });
});

test("a part with an invalid saved value is on, and the others are as saved", async () => {
  const storage = memory();
  const { lineParts } = await started(storage);
  for (const part of Object.values(lineParts)) part.pick("off");
  storage.setItem(lineParts.size.setting.key, "maybe");
  expect((await started(storage)).shownParts()).toEqual({ signature: false, size: true, timeLeft: false, mass: false });
});

test("without storage a choice holds for the session", async () => {
  const { lineParts, shownParts } = await started(undefined);
  expect(shownParts()).toEqual(ALL);
  lineParts.size.pick("off");
  expect(shownParts()).toEqual({ ...ALL, size: false });
});
