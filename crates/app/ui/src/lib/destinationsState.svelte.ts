// Whether the Destinations box is open, and whether it is folded to its
// heading (spec #614, L2). Kept apart from the map's component, which is
// made anew for each map, and on this installation, across restarts.

import { browserStorage, type UiStorage } from "./uiStorage";

const OPEN = "polarized.destinationsOpen";
const FOLDED = "polarized.destinationsFolded";

export class DestinationsState {
  readonly #storage: UiStorage | null;
  #open: boolean;
  #folded: boolean;

  constructor(storage = browserStorage()) {
    this.#storage = storage;
    this.#open = $state(this.#load(OPEN, true));
    this.#folded = $state(this.#load(FOLDED, false));
  }

  get open(): boolean {
    return this.#open;
  }

  /** Whether it shows only its heading while open. */
  get folded(): boolean {
    return this.#folded;
  }

  toggle(): void {
    this.#open = !this.#open;
    this.#save(OPEN, this.#open);
  }

  toggleFolded(): void {
    this.#folded = !this.#folded;
    this.#save(FOLDED, this.#folded);
  }

  #load(key: string, initial: boolean): boolean {
    try {
      const saved = this.#storage?.getItem(key);
      return saved === "true" || saved === "false" ? saved === "true" : initial;
    } catch {
      return initial;
    }
  }

  #save(key: string, value: boolean): void {
    try {
      this.#storage?.setItem(key, String(value));
    } catch {
      // Not remembered; it still applies for this session.
    }
  }
}

export const destinationsState = new DestinationsState();
