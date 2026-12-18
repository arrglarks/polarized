import { markHandled } from "./shortcuts";
import { SearchAnswers } from "./systemSearch";

/** The key event properties the box reads. */
export interface SearchKey {
  key: string;
  preventDefault(): void;
}

/**
 * A system search's combobox (spec §12, ADR 0016 rules 16 and 31): the text
 * in the field, the hits that answer it and the active hit.
 *
 * Up and Down move the active hit, the first by default. Enter commits the
 * active hit, only while the hits answer the text in the field. Esc closes
 * the list, then clears the text, then passes up. After a commit the text
 * clears, and the field keeps focus.
 */
export class SearchBox<Hit> {
  query = $state("");
  hits = $state.raw<Hit[]>([]);
  /** The index of the active hit. */
  active = $state(0);
  /** Whether the list is open; it shows only with hits in it. */
  open = $state(false);

  #answers: SearchAnswers<Hit>;
  #onPick: (hit: Hit) => unknown;

  constructor(find: (query: string) => Promise<Hit[]>, onPick: (hit: Hit) => unknown) {
    this.#onPick = onPick;
    this.#answers = new SearchAnswers(find, (hits) => {
      this.hits = hits;
      this.active = 0;
    });
  }

  /** Whether the list shows. */
  get expanded(): boolean {
    return this.open && this.hits.length > 0;
  }

  /** The text in the field changed to `query`. */
  type(query: string): void {
    this.query = query;
    this.search();
  }

  /** Searches for the text in the field and opens the list for the answer. */
  search(): void {
    this.open = true;
    this.#answers.ask(this.query);
  }

  /** Closes the list: focus left the field, or a click landed outside. */
  close(): void {
    this.open = false;
  }

  /** Commits `hit`: the text clears and the list closes. */
  async pick(hit: Hit): Promise<void> {
    this.query = "";
    this.open = false;
    this.#answers.clear();
    await this.#onPick(hit);
  }

  /** Handles a key in the field, marking the keys it acts on as handled. */
  keydown(event: SearchKey): void {
    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp":
        if (this.hits.length === 0) return;
        markHandled(event);
        if (!this.open) {
          this.open = true;
          return;
        }
        this.active =
          event.key === "ArrowDown"
            ? Math.min(this.active + 1, this.hits.length - 1)
            : Math.max(this.active - 1, 0);
        return;
      case "Enter": {
        markHandled(event);
        const hit = this.expanded ? this.#answers.committable(this.active) : undefined;
        if (hit !== undefined) this.pick(hit);
        return;
      }
      case "Escape":
        if (this.expanded) {
          markHandled(event);
          this.open = false;
        } else if (this.query !== "") {
          markHandled(event);
          this.query = "";
          this.open = false;
          this.#answers.clear();
        }
        return;
    }
  }
}
