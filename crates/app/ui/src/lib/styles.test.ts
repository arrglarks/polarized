import { expect, test } from "vitest";

// The button and choice styles live once, in `app.css` (spec #316 §1.1–1.3,
// ADR 0016 rules 24–27 and 31). A component uses them by class and never
// keeps its own copy, so every danger or link button looks the same.
const appCss = (
  import.meta.glob("/src/app.css", { query: "?raw", import: "default", eager: true }) as Record<
    string,
    string
  >
)["/src/app.css"];

const components = import.meta.glob("/src/**/*.svelte", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** A component's `<style>` block, or "" if it has none. */
function styleOf(text: string): string {
  return text.match(/<style[^>]*>([\s\S]*?)<\/style>/)?.[1] ?? "";
}

/** Whether `css` has a rule whose selector list mentions `selector`. */
function hasRule(css: string, selector: RegExp): boolean {
  for (const m of css.matchAll(/([^{}]+)\{/g)) {
    if (selector.test(m[1])) return true;
  }
  return false;
}

test("app.css defines the primary, danger, link and icon button styles", () => {
  expect(hasRule(appCss, /button\.primary\b/)).toBe(true);
  expect(hasRule(appCss, /button\.danger\b/)).toBe(true);
  expect(hasRule(appCss, /button\.link\b/)).toBe(true);
  expect(hasRule(appCss, /button\.icon\b/)).toBe(true);
  expect(hasRule(appCss, /button\.icon\.danger\b/)).toBe(true);
});

test("app.css draws chips as radios and list options as options", () => {
  expect(hasRule(appCss, /\.chip\[role="radio"\]\[aria-checked="true"\]/)).toBe(true);
  expect(hasRule(appCss, /\.option\[role="option"\]\[aria-selected="true"\]/)).toBe(true);
});

test("app.css draws toggles as pressed buttons", () => {
  expect(hasRule(appCss, /\.toggles > button\[aria-pressed="true"\]/)).toBe(true);
});

test("every control shows the 2px accent focus ring", () => {
  const ring = appCss.match(/([^{}]*:focus-visible[^{}]*)\{([^}]*)\}/);
  expect(ring, "no :focus-visible rule in app.css").not.toBeNull();
  for (const control of ["button", "input", "select", "textarea", "a"]) {
    expect(ring![1]).toMatch(new RegExp(`(^|[\\s,(])${control}:focus-visible`));
  }
  expect(ring![2]).toMatch(/outline:\s*2px solid var\(--accent\)/);
});

test("no component keeps its own danger, link or ghost style", () => {
  expect(Object.keys(components).length).toBeGreaterThan(5);
  for (const [file, text] of Object.entries(components)) {
    const css = styleOf(text);
    expect(hasRule(css, /(^|[\s,])(button)?\.danger\b(?!\.)/), `${file} styles .danger`).toBe(false);
    expect(hasRule(css, /\.link\b/), `${file} styles .link`).toBe(false);
    expect(text, `${file} has a .ghost button`).not.toMatch(/<button[^>]*class="[^"]*\bghost\b/);
  }
});

test("every glyph button uses the icon style", () => {
  for (const [file, text] of Object.entries(components)) {
    for (const m of text.matchAll(/<button\b([^>]*)>\s*([×✎])\s*<\/button\s*>/g)) {
      expect(m[1], `${file}: the ${m[2]} button`).toMatch(/class="[^"]*\bicon\b/);
    }
  }
});

test("no component hides the focus ring", () => {
  for (const [file, text] of Object.entries(components)) {
    for (const m of styleOf(text).matchAll(/([^{}]+)\{([^}]*)\}/g)) {
      if (/:focus(-visible)?\b/.test(m[1])) {
        expect(m[2], `${file} hides the focus ring on ${m[1].trim()}`).not.toMatch(/outline:\s*none/);
      }
    }
  }
});
