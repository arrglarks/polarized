import { describe, expect, test } from "vitest";
import { classColour } from "./classColour";

// The class palette (#351) lives once, in `app.css`. These checks read it as
// text, for each theme, so a colour changed there is checked here.
const appCss = (
  import.meta.glob("/src/app.css", { query: "?raw", import: "default", eager: true }) as Record<
    string,
    string
  >
)["/src/app.css"];

/** The custom properties declared in `block`. */
function propsIn(block: string): Record<string, string> {
  const props: Record<string, string> = {};
  for (const m of block.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) props[m[1]] = m[2].trim();
  return props;
}

/** What the dark theme overrides when the system is dark. */
const darkBySystem = propsIn(
  appCss.match(
    /@media \(prefers-color-scheme: dark\)\s*\{\s*:root:not\(\[data-theme="light"\]\)\s*\{([^}]*)\}/,
  )?.[1] ?? "",
);
/** What it overrides when Dark is picked (#574). */
const darkByPick = propsIn(appCss.match(/^:root\[data-theme="dark"\]\s*\{([^}]*)\}/m)?.[1] ?? "");

/** Each theme's custom properties: light is `:root`, dark overrides it. */
function themes(): Record<"light" | "dark", Record<string, string>> {
  const light = propsIn(appCss.match(/^:root\s*\{([^}]*)\}/m)?.[1] ?? "");
  const dark = darkBySystem;
  return { light, dark: { ...light, ...dark } };
}

/** Every class the view names (`TargetClass::all` in the core crate). */
const CLASSES = [
  "HS", "LS", "NS", "Pochven", "Thera",
  "C1", "C2", "C3", "C4", "C5", "C6",
  "C13", "C14", "C15", "C16", "C17", "C18",
];
const KNOWN_SPACE = ["HS", "LS", "NS"];
const RAMP = ["C1", "C2", "C3", "C4", "C5", "C6"];
const DRIFTER = ["C14", "C15", "C16", "C17", "C18"];
/** The colour of class text on a badge or chip. */
const BADGE_TEXT = "--class-text";

/** `cls`'s colour in `theme`, as `#rrggbb`. */
function colourOf(theme: Record<string, string>, cls: string | null): string {
  const name = classColour(cls).match(/^var\((--[\w-]+)/)![1];
  return hexIn(theme, name);
}

function hexIn(theme: Record<string, string>, name: string): string {
  const ref = theme[name]?.match(/^var\((--[\w-]+)\)$/);
  if (ref) return hexIn(theme, ref[1]);
  const value = theme[name];
  expect(value, `${name} is not defined`).toBeDefined();
  expect(value, `${name} is not a #rrggbb colour`).toMatch(/^#[0-9a-f]{6}$/i);
  return value;
}

test("the dark theme is the same whether the system or the user picks it", () => {
  expect(darkBySystem).toHaveProperty("--bg");
  expect(darkByPick).toEqual(darkBySystem);
});

describe.each(["light", "dark"] as const)("the %s theme", (name) => {
  const theme = themes()[name];

  test("defines a colour for every class, and for none", () => {
    for (const cls of [...CLASSES, null]) colourOf(theme, cls);
    hexIn(theme, BADGE_TEXT);
  });
});

describe.each(["light", "dark"] as const)("the %s theme's class colours", (name) => {
  const theme = themes()[name];
  const colour = (cls: string | null) => colourOf(theme, cls);
  const jSpace = CLASSES.filter((c) => !KNOWN_SPACE.includes(c));

  test("keep class text AA-readable on every badge", () => {
    const text = hexIn(theme, BADGE_TEXT);
    for (const cls of [...CLASSES, null]) {
      const ratio = contrast(colourOf(theme, cls), text);
      expect(ratio, `${cls ?? "no class"}: ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(4.5);
    }
  });

  test("keep class text AA-readable on an inferred class's toned-down badge (#424)", () => {
    const text = hexIn(theme, BADGE_TEXT);
    const unknown = colourOf(theme, null);
    const strength = theme["--class-inferred-strength"]?.match(/^(\d+(?:\.\d+)?)%$/)?.[1];
    expect(strength, "--class-inferred-strength is not a percentage").toBeDefined();
    for (const cls of CLASSES) {
      const toned = mix(colourOf(theme, cls), unknown, Number(strength) / 100);
      const ratio = contrast(toned, text);
      expect(ratio, `inferred ${cls}: ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(4.5);
    }
  });

  test("keep every J-space class and Pochven clear of high-, low- and null-sec", () => {
    for (const cls of jSpace) {
      for (const k of KNOWN_SPACE) {
        const d = deltaE2000(colour(cls), colour(k));
        expect(d, `${cls} against ${k}: ΔE ${d.toFixed(1)}`).toBeGreaterThanOrEqual(MIN_APART);
      }
    }
  });

  test("tell every J-space class, Pochven and no class from each other", () => {
    const told = [...jSpace, null];
    for (const [i, a] of told.entries()) {
      for (const b of told.slice(i + 1)) {
        if (DRIFTER.includes(a ?? "") && DRIFTER.includes(b ?? "")) continue;
        const d = deltaE2000(colour(a), colour(b));
        expect(d, `${a ?? "no class"} against ${b ?? "no class"}: ΔE ${d.toFixed(1)}`).toBeGreaterThanOrEqual(
          MIN_APART,
        );
      }
    }
  });

  test("give the Drifter classes one colour", () => {
    for (const cls of DRIFTER) expect(colour(cls), cls).toBe(colour("C14"));
  });

  test("get warmer from C1 to C6", () => {
    for (const [i, cls] of RAMP.slice(1).entries()) {
      const below = RAMP[i];
      expect(warmth(colour(cls)), `${cls} is no warmer than ${below}`).toBeGreaterThan(
        warmth(colour(below)),
      );
    }
  });
});

/** The least CIEDE2000 distance between two classes' colours. */
const MIN_APART = 12;

function rgb(hex: string): [number, number, number] {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as [number, number, number];
}

/** `color-mix(in srgb, a share, b)`, as `#rrggbb`. */
function mix(a: string, b: string, share: number): string {
  const [x, y] = [rgb(a), rgb(b)];
  return (
    "#" +
    x
      .map((c, i) => Math.round((c * share + y[i] * (1 - share)) * 255))
      .map((c) => c.toString(16).padStart(2, "0"))
      .join("")
  );
}

function linear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** WCAG relative luminance. */
function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map(linear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio. */
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** CIE L*a*b* under D65. */
function lab(hex: string): [number, number, number] {
  const [r, g, b] = rgb(hex).map(linear);
  const xyz = [
    (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047,
    0.2126 * r + 0.7152 * g + 0.0722 * b,
    (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883,
  ];
  const [fx, fy, fz] = xyz.map((t) =>
    t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116,
  );
  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}

/** CIEDE2000 colour difference (Sharma, Wu and Dalal 2005). */
function deltaE2000(x: string, y: string): number {
  const rad = Math.PI / 180;
  const [L1, a1, b1] = lab(x);
  const [L2, a2, b2] = lab(y);
  const Cbar = (Math.hypot(a1, b1) + Math.hypot(a2, b2)) / 2;
  const G = 0.5 * (1 - Math.sqrt(Cbar ** 7 / (Cbar ** 7 + 25 ** 7)));
  const ap1 = (1 + G) * a1;
  const ap2 = (1 + G) * a2;
  const Cp1 = Math.hypot(ap1, b1);
  const Cp2 = Math.hypot(ap2, b2);
  const hue = (b: number, a: number) => {
    if (a === 0 && b === 0) return 0;
    const h = Math.atan2(b, a) / rad;
    return h < 0 ? h + 360 : h;
  };
  const hp1 = hue(b1, ap1);
  const hp2 = hue(b2, ap2);
  let dh = 0;
  if (Cp1 * Cp2 !== 0) {
    dh = hp2 - hp1;
    if (dh > 180) dh -= 360;
    else if (dh < -180) dh += 360;
  }
  const dL = L2 - L1;
  const dC = Cp2 - Cp1;
  const dH = 2 * Math.sqrt(Cp1 * Cp2) * Math.sin((dh * rad) / 2);
  const Lbar = (L1 + L2) / 2;
  const Cpbar = (Cp1 + Cp2) / 2;
  let hbar = hp1 + hp2;
  if (Cp1 * Cp2 !== 0) {
    if (Math.abs(hp1 - hp2) > 180) hbar += hbar < 360 ? 360 : -360;
    hbar /= 2;
  }
  const T =
    1 -
    0.17 * Math.cos((hbar - 30) * rad) +
    0.24 * Math.cos(2 * hbar * rad) +
    0.32 * Math.cos((3 * hbar + 6) * rad) -
    0.2 * Math.cos((4 * hbar - 63) * rad);
  const dTheta = 30 * Math.exp(-(((hbar - 275) / 25) ** 2));
  const RC = 2 * Math.sqrt(Cpbar ** 7 / (Cpbar ** 7 + 25 ** 7));
  const SL = 1 + (0.015 * (Lbar - 50) ** 2) / Math.sqrt(20 + (Lbar - 50) ** 2);
  const SC = 1 + 0.045 * Cpbar;
  const SH = 1 + 0.015 * Cpbar * T;
  const RT = -Math.sin(2 * dTheta * rad) * RC;
  return Math.sqrt(
    (dL / SL) ** 2 + (dC / SC) ** 2 + (dH / SH) ** 2 + RT * (dC / SC) * (dH / SH),
  );
}

/** Warm–cool, from Ou, Luo, Woodcock and Wright (2004): higher is warmer. */
function warmth(hex: string): number {
  const [, a, b] = lab(hex);
  const chroma = Math.hypot(a, b);
  return -0.5 + 0.02 * chroma ** 1.07 * Math.cos(Math.atan2(b, a) - 50 * (Math.PI / 180));
}
