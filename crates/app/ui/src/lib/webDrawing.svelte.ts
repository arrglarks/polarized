// The page's side of the web worker (#688 D27): which pictures of a map it
// is asked for, which one shows, and what to tell the member meanwhile.

import type { MapId } from "./bindings";
import { errorMessage } from "./errors";
import type { Picture, WebMap } from "./web/web";
import type { MapAndFolds } from "./webMap";
import { webPictures, type LastPicture, type WebPictures } from "./webPictures";
import type { Answer, Order } from "./webWorker";

export type { Answer, Order } from "./webWorker";

/** What is used of a `Worker`. */
type Drawer = Pick<Worker, "terminate"> & {
  postMessage(order: Order): void;
  onmessage: ((event: MessageEvent<Answer>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
};

// `new URL` is how Vite finds the worker's script and builds a file of it,
// which the content security policy lets load, as it comes with the app.
const startWorker = (): Drawer => new Worker(new URL("./webWorker.ts", import.meta.url), { type: "module" });

/** What stands on the map's lines, as far as the web has to know it. */
type Written = Pick<Order, "labelWidths" | "signatures">;

/** A map to work out. */
interface Wanted extends Written, Pick<Order, "map"> {
  /** `map` and `signatures` as text: with the same, it has the same picture. */
  key: string;
  /** What `map` was made of. */
  of: MapAndFolds;
  /** The map is to be tidied up. */
  tidyUp?: boolean;
  /** That tidy up has started over with a newer map. */
  again?: boolean;
  /** A tidy up is to be undone: the picture from before it. */
  undoTidyUp?: Picture;
}

/** How long a picture may take, in ms, before a message says so (#688 D29). */
const QUIET = 400;

/**
 * One map's web while that map shows. What waits, and what is dropped, is
 * decided here and not in the worker (#688 D34): one picture is worked out at
 * a time, and what has changed meanwhile waits for it. Only a tidy up starts
 * over for a change, once (D49).
 */
export class WebDrawing {
  readonly #mapId: MapId;
  readonly #pictures: WebPictures;
  readonly #start: () => Drawer;
  readonly #onError: (e: unknown) => void;
  readonly #onTidyUp: (before: Picture | null) => void;
  /** The last picture worked out, which the next goes on from. It isn't
   * shown before it is up to date (D33). */
  #last: LastPicture | null;
  /** Whether `#last` is known: the file is read when the map first shows. */
  #loading: "not yet" | "now" | "done";
  #shown: { picture: Picture; of: MapAndFolds; anew: boolean } | null = $state.raw(null);
  /** Whether the map has shown as a tree since it was opened. */
  #wasTree = $state(false);
  /** Whether the member knows that the map can't be drawn. */
  #failed = false;
  #worker: Drawer | null = null;
  /** What the worker is on, and what it is to do after that. */
  #current: Wanted | null = $state.raw(null);
  #next: Wanted | null = $state.raw(null);
  /** The newest map, whether or not it is drawn yet. */
  #newest: Wanted | null = null;
  /** The last map the worker couldn't draw. */
  #failedKey: string | null = null;
  /** Whether it takes long enough to say so. */
  #slow = $state(false);
  #quiet: ReturnType<typeof setTimeout> | undefined;

  constructor(
    mapId: MapId,
    {
      onError,
      onTidyUp,
      pictures = webPictures,
      start = startWorker,
    }: {
      onError: (e: unknown) => void;
      /** A tidy up is done and shows. `before` is the picture it replaced, for
       * `undoTidyUp`, or `null` if nothing better was found (#688 D47, D51). */
      onTidyUp: (before: Picture | null) => void;
      pictures?: WebPictures;
      start?: () => Drawer;
    },
  ) {
    this.#mapId = mapId;
    this.#onError = onError;
    this.#onTidyUp = onTidyUp;
    this.#pictures = pictures;
    this.#start = start;
    this.#last = pictures.get(mapId);
    this.#loading = this.#last === null ? "not yet" : "done";
  }

  /** The picture to show. While the next one is worked out it stays (D28).
   * `null` before the first one, and after a failure. */
  get picture(): Picture | null {
    return this.#shown?.picture ?? null;
  }

  /** The map that `picture` is of, as it was given to `draw`. */
  get map(): MapAndFolds | null {
    return this.#shown?.of ?? null;
  }

  /** Whether `picture` is the first since the map was opened, and drawn from
   * scratch: the pan and zoom the map had mean nothing then (D33). */
  get drawnAnew(): boolean {
    return this.#shown?.anew ?? false;
  }

  /** Whether the map shows as a tree with the web chosen: because it did so
   * before and its picture isn't ready yet (#688 D56), or because the web
   * can't be drawn. A map opened as a web shows nothing until then (D29). */
  get showsTree(): boolean {
    return this.#wasTree && this.#shown === null;
  }

  /** Whether a tidy up is being worked out, or waits for what is. */
  get tidying(): boolean {
    return (this.#current?.tidyUp || this.#next?.tidyUp) === true;
  }

  /** Whether there is a picture to tidy up, and it isn't being tidied up already (D49). */
  get canTidyUp(): boolean {
    return this.#shown !== null && !this.tidying;
  }

  /** What to tell the member while a picture takes long (D29). */
  get message(): string | null {
    if (!this.#slow) return null;
    if (this.tidying) return "Tidying up the map…";
    return Object.keys(this.picture?.cards ?? {}).length === 0 ? "Drawing the map…" : "Arranging the map…";
  }

  /**
   * The map has become `map`, made of `of`. A change during a calculation
   * waits for it to finish, and then everything since is worked out as one
   * update (D34). A tidy up starts over with the first change instead, so
   * that both show together (D49). A map drawn already, with the same
   * signatures on its lines, isn't worked out again: only its labels can say
   * something else, and then they stay where they are (D23).
   */
  draw(map: WebMap, { labelWidths, signatures }: Written, of: MapAndFolds): void {
    const wanted = { map, labelWidths, signatures, of, key: JSON.stringify([map, signatures]) };
    this.#newest = wanted;
    const { tidyUp, again, key } = this.#current ?? {};
    if (this.#loading !== "done") {
      this.#next = wanted;
      if (this.#loading === "not yet") void this.#load();
    } else if (tidyUp && !again && wanted.key !== key) {
      this.#stopWorker();
      this.#ask({ ...wanted, tidyUp, again: true });
    } else if (this.#current !== null) {
      this.#next = { ...wanted, tidyUp: this.#next?.tidyUp };
    } else if (this.#last !== null && this.#last.key === wanted.key) {
      this.#failed = false;
      this.#shown ??= { picture: this.#last.picture, of, anew: false };
    } else if (wanted.key !== this.#failedKey) {
      this.#beQuiet();
      this.#ask(wanted);
    }
  }

  /** Has the map that shows drawn from scratch (GLOSSARY "Tidy up"), once
   * what is being worked out is done. `onTidyUp` says what came of it. */
  tidyUp(): void {
    if (!this.canTidyUp || this.#newest === null) return;
    const wanted = { ...this.#newest, tidyUp: true };
    if (!this.#slow) this.#beQuiet();
    if (this.#current === null) this.#ask(wanted);
    else this.#next = wanted;
  }

  /**
   * Undoes a tidy up: brings back the whole picture from `before` it, as
   * `onTidyUp` gave it, with all that has changed since as one update (D52).
   * It waits for nothing, as whatever is being worked out would be replaced.
   * Rust is asked first, so by now the map may no longer show as the web:
   * then `draw` goes on from the old picture.
   */
  undoTidyUp(before: Picture): void {
    if (this.#newest === null || (this.#shown === null && this.#current === null)) return this.#goOnFrom(before);
    if (this.#current !== null) this.#stopWorker();
    this.#next = null;
    this.#beQuiet();
    this.#ask({ ...this.#newest, undoTidyUp: before });
  }

  /** The map no longer shows as the web, but as a tree or not at all: drops
   * what is being worked out. The last picture is kept, for `draw` to go on
   * from (D57): with an undo that wasn't worked out yet, the one it was to
   * bring back. A map that couldn't be drawn is tried again then. */
  stop(): void {
    this.#stopWorker();
    const undone = this.#current?.undoTidyUp;
    if (undone) this.#goOnFrom(undone);
    this.#current = this.#next = this.#shown = null;
    this.#wasTree = true;
    [this.#failed, this.#failedKey] = [false, null];
    this.#noLongerSlow();
  }

  async #load(): Promise<void> {
    this.#loading = "now";
    this.#last = await this.#pictures.load(this.#mapId);
    this.#loading = "done";
    const next = this.#next;
    this.#next = null;
    this.#drawNext(next);
  }

  /** Draws the map as it has become meanwhile. */
  #drawNext(next: Wanted | null): void {
    if (next !== null) this.draw(next.map, next, next.of);
  }

  #ask(wanted: Wanted): void {
    const { map, labelWidths, signatures, tidyUp, undoTidyUp } = wanted;
    this.#current = wanted;
    try {
      this.#worker ??= this.#started();
      // With none of its pictures showing, the map wasn't open, or showed as a tree.
      const away = this.#shown === null;
      const previous = this.#last?.picture ?? null;
      this.#worker.postMessage({ previous, map, labelWidths, signatures, away, tidyUp, undoTidyUp });
    } catch (e) {
      this.#breakDown(errorMessage(e));
    }
  }

  #started(): Drawer {
    const worker = this.#start();
    worker.onmessage = ({ data }) => this.#answered(data);
    // The worker catches what `web` throws, so the script itself is at fault:
    // most likely it didn't load, which browsers say without a message.
    worker.onerror = (event) => this.#breakDown(event.message || "its worker didn't start");
    return worker;
  }

  /** Whatever it still says is heard no more. */
  #stopWorker(): void {
    if (this.#worker === null) return;
    this.#worker.onmessage = this.#worker.onerror = null;
    this.#worker.terminate();
    this.#worker = null;
  }

  #breakDown(error: string): void {
    this.#stopWorker();
    this.#answered({ error });
  }

  #keep(last: LastPicture): void {
    this.#last = last;
    this.#pictures.keep(this.#mapId, last, this.#onError);
  }

  /** Has `draw` go on from `picture` with all that has changed since, as it has no key. */
  #goOnFrom(picture: Picture): void {
    this.#keep({ picture, key: null });
  }

  /** Says nothing for as long as `QUIET`. */
  #beQuiet(): void {
    this.#noLongerSlow();
    this.#quiet = setTimeout(() => (this.#slow = true), QUIET);
  }

  #noLongerSlow(): void {
    clearTimeout(this.#quiet);
    this.#slow = false;
  }

  #answered(answer: Answer): void {
    const answered = this.#current!;
    const { key, of, tidyUp, undoTidyUp } = answered;
    let next = this.#next;
    this.#current = this.#next = null;
    // The time of a tidy up that waited counts from when it was asked for.
    if (!next?.tidyUp || "error" in answer) this.#noLongerSlow();
    if ("picture" in answer) {
      const { picture } = answer;
      const before = this.#shown?.picture ?? null;
      this.#keep({ picture, key });
      this.#shown = { picture, of, anew: before === null && picture.fromScratch };
      [this.#failed, this.#failedKey] = [false, null];
      if (tidyUp) this.#onTidyUp(picture.tidiedUp ? before : null);
    } else if (tidyUp || undoTidyUp) {
      // The picture there is stays, and still has to follow the map.
      const failed = tidyUp ? "The map can't be tidied up" : "The tidy up can't be undone";
      this.#onError(new Error(`${failed}: ${answer.error}`));
      next ??= answered;
    } else {
      const told = this.#failed;
      this.#shown = null;
      this.#wasTree = true;
      [this.#failed, this.#failedKey] = [true, key];
      if (!told) this.#onError(new Error(`The web can't be drawn, so the map shows as a tree: ${answer.error}`));
    }
    // After a failure, one that waits is dropped too.
    if (next?.tidyUp && "picture" in answer) this.#ask(next);
    else this.#drawNext(next);
  }
}
