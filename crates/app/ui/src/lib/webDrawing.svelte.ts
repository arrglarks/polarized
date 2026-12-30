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

/** A map to work out. */
interface Wanted extends Omit<Order, "previous" | "away"> {
  key: string;
  /** What `map` was made of. */
  of: MapAndFolds;
}

/** How long a picture may take, in ms, before a message says so (#688 D29). */
const QUIET = 400;

/**
 * One map's web while that map shows. What waits, and what is dropped, is
 * decided here and not in the worker (#688 D34): one picture is worked out at
 * a time, and what has changed meanwhile waits for it.
 */
export class WebDrawing {
  readonly #mapId: MapId;
  readonly #pictures: WebPictures;
  readonly #start: () => Drawer;
  readonly #onError: (e: unknown) => void;
  /** The last picture worked out, which the next goes on from. It isn't
   * shown before it is up to date (D33). */
  #last: LastPicture | null;
  /** Whether `#last` is known: the file is read when the map first shows. */
  #loading: "not yet" | "now" | "done";
  #shown: { picture: Picture; of: MapAndFolds; anew: boolean } | null = $state.raw(null);
  #failed = $state(false);
  #worker: Drawer | null = null;
  /** What the worker is on, and what it is to do after that. */
  #current: Wanted | null = null;
  #next: Wanted | null = null;
  /** The last map the worker couldn't draw. */
  #failedKey: string | null = null;
  #message: string | null = $state(null);
  #quiet: ReturnType<typeof setTimeout> | undefined;

  constructor(
    mapId: MapId,
    {
      onError,
      pictures = webPictures,
      start = startWorker,
    }: { onError: (e: unknown) => void; pictures?: WebPictures; start?: () => Drawer },
  ) {
    this.#mapId = mapId;
    this.#onError = onError;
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

  /** Whether the map couldn't be drawn as it is now. */
  get failed(): boolean {
    return this.#failed;
  }

  /** What to tell the member while a picture takes long (D29). */
  get message(): string | null {
    return this.#message;
  }

  /**
   * The map has become `map`, made of `of`. A change during a calculation
   * waits for it to finish, and then everything since is worked out as one
   * update (D34). A map drawn already isn't worked out again: only its labels
   * can say something else, and then they stay where they are (D23).
   */
  draw(map: WebMap, labelWidths: Order["labelWidths"], of: MapAndFolds): void {
    const wanted = { map, labelWidths, of, key: JSON.stringify(map) };
    if (this.#loading !== "done") {
      this.#next = wanted;
      if (this.#loading === "not yet") void this.#load();
    } else if (this.#current !== null) {
      this.#next = wanted;
    } else if (this.#last !== null && this.#last.key === wanted.key) {
      this.#failed = false;
      this.#shown ??= { picture: this.#last.picture, of, anew: false };
    } else if (wanted.key !== this.#failedKey) {
      this.#ask(wanted);
    }
  }

  /** The map no longer shows as the web: drops what is being worked out. The
   * last picture is kept, for `draw` to go on from. */
  stop(): void {
    this.#stopWorker();
    this.#next = this.#shown = null;
    this.#finish();
  }

  async #load(): Promise<void> {
    this.#loading = "now";
    this.#last = await this.#pictures.load(this.#mapId);
    this.#loading = "done";
    this.#drawNext();
  }

  /** Draws the map as it has become meanwhile. */
  #drawNext(): void {
    const next = this.#next;
    this.#next = null;
    if (next !== null) this.draw(next.map, next.labelWidths, next.of);
  }

  #ask(wanted: Wanted): void {
    const { map, labelWidths } = wanted;
    this.#current = wanted;
    const first = Object.keys(this.picture?.cards ?? {}).length === 0;
    this.#quiet = setTimeout(() => (this.#message = first ? "Drawing the map…" : "Arranging the map…"), QUIET);
    try {
      this.#worker ??= this.#started();
      // With none of its pictures showing, the map wasn't open, or showed as a tree.
      const away = this.#shown === null;
      this.#worker.postMessage({ previous: this.#last?.picture ?? null, map, labelWidths, away });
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

  /** The calculation has ended. */
  #finish(): void {
    clearTimeout(this.#quiet);
    this.#message = null;
    this.#current = null;
  }

  #answered(answer: Answer): void {
    const { key, of } = this.#current!;
    this.#finish();
    if ("picture" in answer) {
      const { picture } = answer;
      this.#last = { picture, key };
      this.#pictures.keep(this.#mapId, this.#last, this.#onError);
      this.#shown = { picture, of, anew: this.#shown === null && picture.fromScratch };
      [this.#failed, this.#failedKey] = [false, null];
    } else {
      const told = this.#failed;
      this.#shown = null;
      [this.#failed, this.#failedKey] = [true, key];
      if (!told) this.#onError(new Error(`The web can't be drawn, so the map shows as a tree: ${answer.error}`));
    }
    this.#drawNext();
  }
}
