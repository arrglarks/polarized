import type { MapView } from "./bindings";

/**
 * The selected system of one map. It lives in Rust: the paste target, which
 * follows your character's jumps. One you pick shows at once, and holds
 * until a view that includes it arrives. An edit made just before the pick
 * pushes a view of its own, which can still have the older selection (#371).
 */
export class Selection {
  readonly #view: () => Pick<MapView, "selected" | "picks">;
  /** The latest pick, until Rust answers. */
  #asked = $state.raw<{ system: number | null } | null>(null);
  /** The latest pick Rust took, and the count of picks with it. */
  #taken = $state.raw<{ system: number | null; picks: number } | null>(null);
  /** Settles once Rust has answered every pick so far. */
  #answered: Promise<unknown> = Promise.resolve();

  /** `view` returns the map's latest view. */
  constructor(view: () => Pick<MapView, "selected" | "picks">) {
    this.#view = view;
  }

  /** The selected system, or `null` for none. */
  get current(): number | null {
    if (this.#asked) return this.#asked.system;
    const view = this.#view();
    if (this.#taken && view.picks < this.#taken.picks) return this.#taken.system;
    return view.selected;
  }

  /** Resolves once Rust has answered every pick so far, so that what is sent
   * then comes after them. */
  async settled(): Promise<void> {
    await this.#answered;
  }

  /** Selects `system`, or none. `command` tells Rust, and returns the count
   * of picks with this one. It is called once Rust has answered the picks
   * before it, as Rust can finish commands sent together in any order, and
   * the last pick must win (#373). If it fails, the selection goes back to
   * the one Rust holds, and the error is thrown. */
  async pick(system: number | null, command: () => Promise<number>): Promise<void> {
    const asked = { system };
    this.#asked = asked;
    try {
      const answer = this.#answered.then(command);
      this.#answered = answer.catch(() => {});
      this.#taken = { system, picks: await answer };
    } finally {
      if (this.#asked === asked) this.#asked = null;
    }
  }
}
