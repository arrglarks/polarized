import { beforeEach, expect, test, vi } from "vitest";

// Applies the saved theme before the first paint: a plain script that
// index.html loads ahead of the app, read here as text and run.
const START = Object.values(
  import.meta.glob("/public/theme.js", { query: "?raw", import: "default", eager: true }),
)[0] as string;

let saved: Map<string, string>;
/** `data-theme` on the root element, which app.css goes by. */
let root: { dataset: { theme?: string } };

beforeEach(() => {
  saved = new Map();
  root = { dataset: {} };
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => saved.get(k) ?? null,
    setItem: (k: string, v: string) => void saved.set(k, v),
  });
  vi.stubGlobal("document", { documentElement: root });
  vi.resetModules();
  return () => vi.unstubAllGlobals();
});

/** Starts the app anew: a new page, with what is saved. */
async function start() {
  root.dataset = {};
  vi.resetModules();
  new Function(START)();
  return (await import("./theme")).theme;
}

test("the theme follows the system until one is picked", async () => {
  const theme = await start();
  expect(theme.setting.options.map((o) => o.label)).toEqual(["System", "Light", "Dark"]);
  expect(theme.value).toBe("system");
  expect(root.dataset.theme).toBeUndefined();
});

test.each(["light", "dark"] as const)("%s applies at once, and again at the next start", async (pick) => {
  (await start()).pick(pick);
  expect(root.dataset.theme).toBe(pick);
  const theme = await start();
  expect(theme.value).toBe(pick);
  expect(root.dataset.theme).toBe(pick);
});

test("picking System again goes back to following it", async () => {
  const theme = await start();
  theme.pick("dark");
  theme.pick("system");
  expect(root.dataset.theme).toBeUndefined();
  expect((await start()).value).toBe("system");
  expect(root.dataset.theme).toBeUndefined();
});

test("a saved value that isn't an option follows the system", async () => {
  (await start()).pick("dark");
  const [key] = saved.keys();
  for (const junk of ["", "DARK", "blue", "null"]) {
    saved.set(key, junk);
    expect((await start()).value, junk).toBe("system");
    expect(root.dataset.theme, junk).toBeUndefined();
  }
});

test("storage that throws still lets the app start, and a pick apply", async () => {
  const blocked = () => {
    throw new Error("blocked");
  };
  vi.stubGlobal("localStorage", { getItem: blocked, setItem: blocked });
  const theme = await start();
  expect(root.dataset.theme).toBeUndefined();
  theme.pick("light");
  expect(root.dataset.theme).toBe("light");
});
