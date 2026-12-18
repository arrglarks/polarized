// When the cascade removal question attached to a control opens and closes
// (spec #316 §13). Rust holds the one preview per map; each push says
// whether it is this control's (its trigger). The question opens when the
// preview becomes this control's, and closes as a Cancel when a peer's
// change or another control's removal takes it away. Confirming waits for
// the push in which the preview goes, so focus settles on the page as it
// is after the removal.

/** The question's state, as `FollowUp` has it. */
export interface QuestionState {
  readonly asking: boolean;
  readonly busy: boolean;
}

export class RemovalWatch {
  #mine = false;
  #waiting: (() => void)[] = [];

  /**
   * After each push: whether the preview is this control's now. Says
   * whether the question should open (`"ask"`) or close as a Cancel.
   */
  seen(mine: boolean, question: QuestionState): "ask" | "cancel" | null {
    const was = this.#mine;
    this.#mine = mine;
    if (!mine) {
      for (const resolve of this.#waiting.splice(0)) resolve();
    }
    if (mine && !was && !question.asking) return "ask";
    if (!mine && was && question.asking && !question.busy) return "cancel";
    return null;
  }

  /** Resolves once the preview is no longer this control's, or after `ms`. */
  gone(ms = 3000): Promise<void> {
    if (!this.#mine) return Promise.resolve();
    return new Promise((resolve) => {
      const timer = setTimeout(done, ms);
      function done() {
        clearTimeout(timer);
        resolve();
      }
      this.#waiting.push(done);
    });
  }
}
