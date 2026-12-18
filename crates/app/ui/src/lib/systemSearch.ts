/**
 * Keeps a search box's hits tied to the query they answer (#296).
 *
 * Every keystroke asks a new search, and only the newest one's answer is
 * shown. Until it arrives, the hits on show still answer an older query, so
 * {@link SearchAnswers.committable} offers nothing: Enter must never commit a
 * hit for text that is no longer in the box.
 */
export class SearchAnswers<Hit> {
  /** Counts the searches asked; a search answers only if it is still the newest. */
  #asked = 0;
  /** The search whose answer is on show. */
  #answered = 0;
  #hits: Hit[] = [];
  readonly find: (query: string) => Promise<Hit[]>;
  readonly show: (hits: Hit[]) => void;

  constructor(find: (query: string) => Promise<Hit[]>, show: (hits: Hit[]) => void) {
    this.find = find;
    this.show = show;
  }

  /** Searches for `query`, showing the answer if no newer search was asked
   * meanwhile. A failed search shows no hits; it never rejects. */
  async ask(query: string): Promise<void> {
    const ask = ++this.#asked;
    let found: Hit[];
    try {
      found = await this.find(query);
    } catch {
      found = [];
    }
    if (ask === this.#asked) this.#answer(ask, found);
  }

  /** Clears the hits and drops any search still running, so a late answer
   * can't bring hits back. */
  clear(): void {
    this.#answer(++this.#asked, []);
  }

  /** The hit Enter commits: the hit at `index` (the first by default), but
   * only if it answers the newest search. */
  committable(index = 0): Hit | undefined {
    return this.#answered === this.#asked ? this.#hits[index] : undefined;
  }

  #answer(ask: number, hits: Hit[]) {
    this.#answered = ask;
    this.#hits = hits;
    this.show(hits);
  }
}
