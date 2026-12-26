// The window's notices: problems, good news that goes by itself, and a new
// version of Polarized (#474). One list for the whole window, so `Notices`
// can be drawn where it fits: next to the undo toast in a corner of the map
// area, beside the panel (spec #316 §1.8, #447), or in that corner of the
// window when no map shows.

import { events, type NewVersion, type Notice } from "./bindings";
import { noticeText } from "./paste";

export interface Shown {
  id: number;
  text: string;
  info: boolean;
  /** The version of Polarized it announces, if it does. */
  newVersion?: string;
}

/** How long good news stays up. */
export const INFO_MS = 6000;

export class NoticeList {
  shown = $state<Shown[]>([]);
  #next = 0;

  /** Shows a notice; the app can also call this for its own failures. */
  show = (message: string, info = false): void => {
    const id = this.#next++;
    this.shown = [...this.shown, { id, text: message, info }];
    // Good news goes away by itself; problems stay until dismissed.
    if (info) setTimeout(() => this.dismiss(id), INFO_MS);
  };

  /** Takes notice `id` away. */
  dismiss = (id: number): void => {
    this.shown = this.shown.filter((n) => n.id !== id);
  };

  /** Announces the `installation` topic's new version, which stays until the
   * topic says otherwise: Rust remembers a dismissal. At most one shows. */
  announce = (update: NewVersion | null): void => {
    const announced = this.shown.find((n) => n.newVersion !== undefined);
    if (announced?.newVersion === update?.version) return;
    this.shown = this.shown.filter((n) => n !== announced);
    if (update === null) return;
    const text = `Polarized ${update.version} is out. You have ${update.running}.`;
    const id = this.#next++;
    this.shown = [...this.shown, { id, text, info: true, newVersion: update.version }];
  };

  /** A notice from Rust. The undo toast shows the undoable ones. */
  received = (notice: Notice): void => {
    if (notice.kind === "Undoable") return;
    // A waiting scan is no problem either: another notice says what became
    // of it.
    const info = notice.kind === "PasteAccepted" || notice.kind === "PasteWaiting";
    this.show(noticeText(notice), info);
  };
}

export const notices = new NoticeList();

/**
 * Listens for Rust's notices, for as long as the app runs. Notices are
 * one-off events, not a topic: there is nothing to `get`. Returns what stops it.
 */
export function listenForNotices(list: NoticeList = notices): () => void {
  let stop: (() => void) | undefined;
  let stopped = false;
  events.notice
    .listen(({ payload }) => list.received(payload))
    .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)));
  return () => {
    stopped = true;
    stop?.();
  };
}
