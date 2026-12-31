// The window's notices: problems, good news that goes by itself, those that
// ask to switch a character on for a gated map, which go once one is (#639),
// and those that stand in the `installation` topic: a new version of Polarized
// (#474), and what there is to say about EVE's logs (#541). One list for the
// whole window, so `Notices` can be drawn where it fits: next to the undo toast
// in a corner of the map area, beside the panel (spec #316 §1.8, #447), or in
// that corner of the window when no map shows.

import {
  commands,
  events,
  type LogNotice,
  type MapId,
  type NewVersion,
  type Notice,
} from "./bindings";
import { logNoticeText } from "./eveLogs";
import { noticeText } from "./paste";

export interface Shown {
  id: number;
  text: string;
  info: boolean;
  /** Set on a notice that Rust keeps in the `installation` topic. */
  standing?: Standing;
  /** The gated map it asks to switch a character on for: it goes once one is. */
  needsCharacter?: MapId;
}

/** A notice that stays until the topic says otherwise. It has a button, and
 * Rust remembers that it was dismissed. At most one shows about each thing. */
export interface Standing {
  about: "version" | "logs";
  label: string;
  /** The button was pressed. */
  act: () => Promise<unknown>;
  dismiss: () => Promise<unknown>;
}

/** How long good news stays up. */
export const INFO_MS = 6000;

export class NoticeList {
  shown = $state<Shown[]>([]);
  #next = 0;
  /** The gated maps with no character switched on, once known. */
  #withoutCharacter: MapId[] | null = null;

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

  /** Takes in the `characters` topic's gated maps with no character switched
   * on. The notice that asks for one goes once its map isn't among them. */
  needCharacter = (maps: MapId[]): void => {
    this.#withoutCharacter = maps;
    const done = (n: Shown) => n.needsCharacter !== undefined && !maps.includes(n.needsCharacter);
    if (this.shown.some(done)) this.shown = this.shown.filter((n) => !done(n));
  };

  /** Announces the `installation` topic's new version. */
  announce = (update: NewVersion | null): void => {
    if (update === null) return this.#stand("version", null);
    const { version, running } = update;
    this.#stand("version", {
      text: `Polarized ${version} is out. You have ${running}.`,
      info: true,
      label: "View release",
      act: () => commands.openRelease(version),
      dismiss: () => commands.dismissNewVersion(version),
    });
  };

  /** Shows the `installation` topic's notice about EVE's logs. */
  tellOfLogs = (notice: LogNotice | null): void => {
    if (notice === null) return this.#stand("logs", null);
    this.#stand("logs", {
      text: logNoticeText(notice),
      info: notice.kind === "MacHint",
      label: "Choose folder…",
      // The hint also switches reading on, which asks for the folder first.
      act: () =>
        notice.kind === "MacHint" ? commands.setLogReading(true) : commands.chooseLogFolder(),
      dismiss: () => commands.dismissLogNotice(),
    });
  };

  /** Has the topic's notice about `about` be `next`, or none. One that is
   * pushed again keeps its place. */
  #stand(
    about: Standing["about"],
    next: (Pick<Shown, "text" | "info"> & Omit<Standing, "about">) | null,
  ): void {
    const last = this.shown.find((n) => n.standing?.about === about);
    if (last?.text === next?.text) return;
    this.shown = this.shown.filter((n) => n !== last);
    if (next === null) return;
    const { text, info, ...standing } = next;
    this.shown = [...this.shown, { id: this.#next++, text, info, standing: { about, ...standing } }];
  }

  /** A notice from Rust. The undo toast shows the undoable ones. */
  received = (notice: Notice): void => {
    if (notice.kind === "Undoable") return;
    if (notice.kind === "GatedMapCreated" || notice.kind === "GatedMapJoined") {
      const { map_id } = notice;
      // Rust pushes the topic with the new map before this notice. If the map
      // isn't in it any more, a character was switched on in the meantime.
      if (this.#withoutCharacter?.includes(map_id) === false) return;
      const id = this.#next++;
      this.shown = [
        ...this.shown,
        { id, text: noticeText(notice), info: false, needsCharacter: map_id },
      ];
      return;
    }
    // A waiting scan is no problem either: another notice says what became
    // of it.
    const info =
      notice.kind === "PasteAccepted" ||
      notice.kind === "PasteWaiting" ||
      notice.kind === "AddressesAdded";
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
