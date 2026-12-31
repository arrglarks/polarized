/**
 * The removal question (spec #316 §13), apart from its
 * component, `RemovalQuestion`: the words while its removal is previewed
 * (Rust works out what goes; this only says it), when it opens and closes,
 * and what it needs from the map it is in.
 */
import { getContext, setContext } from "svelte";
import type {
  MapId,
  PresenceEntry,
  RemovalPreview,
  RemovalTrigger,
} from "./bindings";

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * "Removing ABC-123 (to J150401) takes only the connection to J150401", or
 * "Removing 3 missing signatures in J123555 takes only 2 connections".
 * Correcting a founding signature (spec #100 §8) reads "Pointing ABC-123 at
 * ‹new› instead of ‹old› hides 5 systems and 6 connections" or "Setting
 * ABC-123 (to ‹old›) back to unknown …".
 */
export function removalHeadline(
  p: RemovalPreview,
  nameOf: (id: number) => string,
): string {
  const to = nameOf(p.to);
  const what =
    p.paste && !p.sig_id
      ? `${plural(p.paste.going.length, "missing signature")} in ${nameOf(p.from)}`
      : p.sig_id
        ? `${p.sig_id} (to ${to})`
        : `${nameOf(p.from)} ↔ ${to}`;
  const doing = !p.repoint
    ? `Removing ${what}`
    : p.repoint.to === null
      ? `Setting ${what} back to unknown`
      : `Pointing ${p.sig_id} at ${p.repoint.to_name ?? nameOf(p.repoint.to)} instead of ${to}`;
  if (p.systems.length > 0) {
    return `${doing} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
  }
  // By the two systems, as a merged hole has two entries.
  const between = new Set(p.connections.map((id) => id.split("@")[0]));
  return between.size > 1
    ? `${doing} takes only ${between.size} connections`
    : `${doing} takes only the connection to ${to}`;
}

/** Pins the removal leaves alone, then characters inside what goes. */
export function removalNotes(
  p: RemovalPreview,
  nameOf: (id: number) => string,
  characters: PresenceEntry[],
): string[] {
  const gone = new Set(p.systems);
  return [
    ...p.lone_pins.map((id) => `${nameOf(id)} stays alone, pinned`),
    ...characters
      .filter((c) => c.system_id !== null && gone.has(c.system_id))
      .map((c) => `${c.name} is inside ${nameOf(c.system_id!)}`),
  ];
}

/** What the removal question says (spec #316 §13). */
export interface RemovalQuestionText {
  /** Asks with the verb: "Remove 4 systems?", "Point ABC-123 at X?" */
  message: string;
  /** The preview: what goes, pins left alone, characters inside. */
  detail: string;
  /** Names the result: "Remove", "Point at ‹X›", "Set back to unknown". */
  verb: string;
  /** The verb's label while it runs. */
  busyVerb: string;
}

export function removalQuestion(
  p: RemovalPreview,
  nameOf: (id: number) => string,
  characters: PresenceEntry[],
): RemovalQuestionText {
  const detail = [removalHeadline(p, nameOf), ...removalNotes(p, nameOf, characters)]
    .map((line) => `${line}.`)
    .join(" ");
  const sig = p.sig_id ?? "the signature";
  if (p.repoint?.to === null) {
    return {
      message: `Set ${sig} back to unknown?`,
      detail,
      verb: "Set back to unknown",
      busyVerb: "Setting…",
    };
  }
  if (p.repoint) {
    const to = p.repoint.to_name ?? nameOf(p.repoint.to);
    return {
      message: `Point ${sig} at ${to}?`,
      detail,
      verb: `Point at ${to}`,
      busyVerb: "Pointing…",
    };
  }
  const what = p.paste
    ? plural(p.paste.going.length, "missing signature")
    : (p.sig_id ?? `the connection to ${nameOf(p.to)}`);
  return { message: `Remove ${what}?`, detail, verb: "Remove", busyVerb: "Removing…" };
}

/** Whether `b` names the same control as `a`. */
export function sameTrigger(a: RemovalTrigger, b: RemovalTrigger | null | undefined): boolean {
  return !!b && JSON.stringify(a) === JSON.stringify(b);
}

/** The question's state, as `FollowUp` has it. */
export interface QuestionState {
  readonly asking: boolean;
  readonly busy: boolean;
}

/**
 * When the removal question attached to a control opens and closes
 * (spec #316 §13). Rust holds the one preview per map; each push says
 * whether it is this control's (its trigger). The question opens when the
 * preview becomes this control's, and closes as a Cancel when a peer's
 * change or another control's removal takes it away. Confirming waits for
 * the push in which the preview goes, so focus settles on the page as it
 * is after the removal.
 */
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

/**
 * What a removal question needs from the map it is in: Rust's
 * preview and the places focus falls back to. MapView provides it; each
 * `RemovalQuestion` reads it, wherever its control is.
 */
export interface RemovalHost {
  readonly mapId: MapId;
  /** The map's previewed removal, as last pushed. */
  readonly removal: RemovalPreview | null;
  /** Characters on the map, to say who is inside what goes. */
  readonly characters: PresenceEntry[];
  nameOf(id: number): string;
  onError(e: unknown): void;
  /** The heading of the panel showing now, if any. */
  panel(): HTMLElement | null;
  /** The selected system's card, if it is on the map. */
  card(): HTMLElement | null;
}

const KEY = Symbol("removal host");

export function provideRemovalHost(host: RemovalHost): void {
  setContext(KEY, host);
}

export function removalHost(): RemovalHost {
  const host = getContext<RemovalHost | undefined>(KEY);
  if (!host) throw new Error("a RemovalQuestion must be inside a MapView");
  return host;
}
