// The page's side of the web worker (#688 D27): which pictures of a map it
// is asked for, which one shows, and what to tell the member meanwhile.

import type { MapId } from "./bindings";
import { errorMessage } from "./errors";
import type { Picture, WebMap } from "./web/web";
import type { MapAndFolds } from "./webMap";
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

/** A picture, and the map it is of. */
interface Drawn {
  picture: Picture;
  /** `keyOf` the map. */
  key: string;
}

/** Each map's last picture. */
export class WebPictures {
  #byMap = new Map<MapId, Drawn>();

  get(mapId: MapId): Drawn | null {
    return this.#byMap.get(mapId) ?? null;
  }

  keep(mapId: MapId, drawn: Drawn): void {
    this.#byMap.set(mapId, drawn);
  }
}

/** The app's one store, kept for as long as the window is open. */
const webPictures = new WebPictures();

/** A map to work out. */
interface Wanted extends Omit<Order, "previous"> {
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
  #last: Drawn | null;
  #shown: { picture: Picture; of: MapAndFolds } | null = $state.raw(null);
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
    if (this.#current !== null) {
      this.#next = wanted;
    } else if (this.#last !== null && wanted.key === this.#last.key) {
      this.#failed = false;
      this.#shown ??= { picture: this.#last.picture, of };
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

  #ask(wanted: Wanted): void {
    const { map, labelWidths } = wanted;
    this.#current = wanted;
    const first = Object.keys(this.picture?.cards ?? {}).length === 0;
    this.#quiet = setTimeout(() => (this.#message = first ? "Drawing the map…" : "Arranging the map…"), QUIET);
    try {
      this.#worker ??= this.#started();
      this.#worker.postMessage({ previous: this.#last?.picture ?? null, map, labelWidths });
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
      this.#pictures.keep(this.#mapId, this.#last);
      this.#shown = { picture, of };
      [this.#failed, this.#failedKey] = [false, null];
    } else {
      const told = this.#failed;
      this.#shown = null;
      [this.#failed, this.#failedKey] = [true, key];
      if (!told) this.#onError(new Error(`The web can't be drawn, so the map shows as a tree: ${answer.error}`));
    }
    const next = this.#next;
    this.#next = null;
    if (next !== null) this.draw(next.map, next.labelWidths, next.of);
  }
}
