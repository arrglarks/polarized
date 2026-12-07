import { expect, test } from "vitest";

// Every source file, as text. Static data and wormhole rules live in Rust
// (ADR 0008): the UI gets them resolved through the topics in `bindings.ts`.
const sources = import.meta.glob("/src/**/*.{ts,svelte}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Packages the UI may import. Anything else needs a reason. */
const ALLOWED = [
  "svelte",
  "@tauri-apps/api/core",
  "@tauri-apps/api/event",
  "@xyflow/svelte",
  "@xyflow/svelte/dist/style.css",
  "@dagrejs/dagre",
  "vitest",
];

test("the UI imports no static data and no wormhole rules", () => {
  const files = Object.keys(sources);
  expect(files.length).toBeGreaterThan(5);
  for (const [file, text] of Object.entries(sources)) {
    for (const m of text.matchAll(/\bfrom\s+"([^"]+)"|\bimport\s+"([^"]+)"/g)) {
      const spec = m[1] ?? m[2];
      if (spec.startsWith(".")) continue;
      expect(ALLOWED, `${file} imports ${spec}`).toContain(spec);
    }
    expect(text, `${file} loads data files`).not.toMatch(/\.(json|tsv|csv)["']/);
  }
});
