// The side panel (system, connection, unknown system) is resizable by
// dragging its left edge or with the arrow keys on that edge. The width is
// the user's: it's kept across panels, maps and restarts.

/** Narrowest the panel goes, in px. */
export const MIN_WIDTH = 240;
/** Width before the user has resized it, in px. */
export const DEFAULT_WIDTH = 330;
/** The map canvas always keeps at least this many px. */
export const MIN_CANVAS = 240;
/** How far one arrow-key press moves the edge, in px. */
export const KEY_STEP = 16;

const STORAGE_KEY = "polarized.panelWidth";

/** `width` kept between `MIN_WIDTH` and what leaves the canvas its room. */
export function clampWidth(width: number, containerWidth: number): number {
  const max = Math.max(MIN_WIDTH, containerWidth - MIN_CANVAS);
  return Math.round(Math.min(max, Math.max(MIN_WIDTH, width)));
}

/** Storage that may be missing or throw (private mode, blocked site data). */
export interface WidthStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

function browserStorage(): WidthStorage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

export function loadWidth(storage = browserStorage()): number {
  try {
    const saved = Number(storage?.getItem(STORAGE_KEY));
    return Number.isFinite(saved) && saved >= MIN_WIDTH ? saved : DEFAULT_WIDTH;
  } catch {
    return DEFAULT_WIDTH;
  }
}

export function saveWidth(width: number, storage = browserStorage()): void {
  try {
    storage?.setItem(STORAGE_KEY, String(width));
  } catch {
    // Not remembered; the panel still resizes for this session.
  }
}
