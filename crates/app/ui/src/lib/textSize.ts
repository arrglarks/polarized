// Text size, a setting (GLOSSARY.md): the percentage the UI's text is drawn
// at, on this installation only. It scales the root font size, and so
// everything sized in rem; the map canvas keeps its own size (`app.css`).

import { browserStorage } from "./uiStorage";

export const MIN_TEXT_SIZE = 50;
export const MAX_TEXT_SIZE = 200;
export const DEFAULT_TEXT_SIZE = 100;
const STEP = 10;

const STORAGE_KEY = "polarized.textSize";

/** The size one step up (`1`) or down (`-1`) from `size`, within range. */
export function stepTextSize(size: number, direction: 1 | -1): number {
  return Math.min(MAX_TEXT_SIZE, Math.max(MIN_TEXT_SIZE, size + direction * STEP));
}

export function loadTextSize(storage = browserStorage()): number {
  try {
    const saved = Number(storage?.getItem(STORAGE_KEY) ?? NaN);
    const valid = saved >= MIN_TEXT_SIZE && saved <= MAX_TEXT_SIZE && saved % STEP === 0;
    return valid ? saved : DEFAULT_TEXT_SIZE;
  } catch {
    return DEFAULT_TEXT_SIZE;
  }
}

export function saveTextSize(size: number, storage = browserStorage()): void {
  try {
    storage?.setItem(STORAGE_KEY, String(size));
  } catch {
    // Not remembered; it still applies for this session.
  }
}

/** Draws the UI at `size` percent. */
export function applyTextSize(size: number): void {
  document.documentElement.style.setProperty("--text-size", String(size / 100));
}
