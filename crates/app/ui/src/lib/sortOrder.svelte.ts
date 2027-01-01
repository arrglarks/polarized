// How the user has sorted the System panel's signatures and its anomalies
// (#798): each by itself, the same for every system and map, and kept on this
// installation across restarts.

import { browserStorage, type UiStorage } from "./uiStorage";

const COLUMNS = ["kind", "id", "name"] as const;
export type Column = (typeof COLUMNS)[number];

export interface Order {
  readonly column: Column;
  readonly descending: boolean;
}

/** Until the user sorts: wormholes come first. */
const INITIAL: Order = { column: "kind", descending: true };

export class SortOrder {
  readonly #key: string;
  readonly #storage: UiStorage | null;
  #order: Order;

  constructor(key: string, storage = browserStorage()) {
    this.#key = key;
    this.#storage = storage;
    this.#order = $state.raw(this.#load());
  }

  get current(): Order {
    return this.#order;
  }

  /** A press on a column's header: sorts by it, ascending, or turns the order
   * round if it is already sorted by that. */
  press(column: Column): void {
    const { column: was, descending } = this.#order;
    this.#order = { column, descending: column === was && !descending };
    try {
      this.#storage?.setItem(this.#key, `${column} ${directionOf(this.#order)}`);
    } catch {
      // Not remembered; it still applies for this session.
    }
  }

  #load(): Order {
    try {
      const saved = this.#storage?.getItem(this.#key);
      const orders = COLUMNS.flatMap((column) => [
        { column, descending: false },
        { column, descending: true },
      ]);
      return orders.find((o) => saved === `${o.column} ${directionOf(o)}`) ?? INITIAL;
    } catch {
      return INITIAL;
    }
  }
}

export function directionOf({ descending }: Order): "ascending" | "descending" {
  return descending ? "descending" : "ascending";
}

export const signatureOrder = new SortOrder("polarized.signatureOrder");
export const anomalyOrder = new SortOrder("polarized.anomalyOrder");
