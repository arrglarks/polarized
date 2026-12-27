// The signature claims picked for one connection, whether in its panel or in
// its row in the System panel. A claim can make another connection take its
// place (ADR 0010), and only Rust's answer says which. A pick made before
// that answer names the connection it replaces, so claims are sent one at a
// time, each for the connection the one before it left.

/** Claims a signature for the connection with this ID, or un-claims one.
 * Answers with the ID of the connection that takes its place, if one does. */
export type Claim = (connection: string) => Promise<string | null>;

export class ConnectionClaims {
  /** The IDs it has had, the latest last. */
  #ids = $state.raw<readonly string[]>([]);
  #unanswered = $state(0);
  #last: Promise<unknown> = Promise.resolve();

  constructor(connection: string) {
    this.#ids = [connection];
  }

  /** Whether `connection` is, or was, the one these claims are for. */
  has(connection: string): boolean {
    return this.#ids.includes(connection);
  }

  /** Whether Rust may still answer that another connection took its place. */
  get waiting(): boolean {
    return this.#unanswered > 0;
  }

  /** The one of `present` that it is now, or `null` if none is known to be:
   * the view can show an earlier one until its next push. */
  among(present: readonly string[]): string | null {
    return this.#ids.filter((id) => present.includes(id)).at(-1) ?? null;
  }

  /** Whether the view, with `present`, has caught up with every answer. Then
   * forget these claims: an undo may bring an old connection back as itself. */
  shownIn(present: readonly string[]): boolean {
    return !this.waiting && !this.#ids.slice(0, -1).some((id) => present.includes(id));
  }

  /** Sends `claim` once those before it are answered. Rejects if Rust refuses
   * it; the claims after it are sent all the same. */
  async send(claim: Claim): Promise<void> {
    this.#unanswered++;
    const sent = this.#last.then(async () => {
      const to = await claim(this.#ids[this.#ids.length - 1]);
      if (to !== null) this.#ids = [...this.#ids.filter((id) => id !== to), to];
    });
    this.#last = sent.catch(() => {});
    try {
      await sent;
    } finally {
      this.#unanswered--;
    }
  }
}
