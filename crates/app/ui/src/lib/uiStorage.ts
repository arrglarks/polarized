// What the UI itself remembers on this installation (the side panel's width,
// and settings such as text size): the webview's `localStorage`, kept across
// restarts. It may be missing or throw (private mode, blocked site data);
// whatever uses it then works for the session only.

export interface UiStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export function browserStorage(): UiStorage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}
