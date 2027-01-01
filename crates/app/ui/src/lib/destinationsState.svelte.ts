// Whether the Destinations box is folded to its heading (spec #614, L2).
// Kept apart from the map's component, which is made anew for each map, and
// on this installation, across restarts.

import { browserStorage, type UiStorage } from "./uiStorage";

const FOLDED = "polarized.destinationsFolded";

export class DestinationsState {
  readonly #storage: UiStorage | null;
  #folded: boolean;

  constructor(storage = browserStorage()) {
    this.#storage = storage;
    this.#folded = $state(this.#load());
  }

  /** Whether it shows only its heading. */
  get folded(): boolean {
    return this.#folded;
  }

  toggleFolded(): void {
    this.#folded = !this.#folded;
    this.#save();
  }

  #load(): boolean {
    try {
      return this.#storage?.getItem(FOLDED) === "true";
    } catch {
      return false;
    }
  }

  #save(): void {
    try {
      this.#storage?.setItem(FOLDED, String(this.#folded));
    } catch {
      // Not remembered; it still applies for this session.
    }
  }
}

export const destinationsState = new DestinationsState();
