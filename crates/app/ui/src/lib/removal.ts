/**
 * The cascade removal question (#84 §6, spec #316 §13), apart from its
 * component, `RemovalQuestion`: the words while its removal is previewed
 * (Rust works out what goes; this only says it), when it opens and closes,
 * and what it needs from the map it is in.
 */
import { getContext, setContext } from "svelte";
import type {
  MapId,
  PastePreview,
  PresenceEntry,
  RemovalChoice,
  RemovalPreview,
  RemovalTrigger,
} from "./bindings";

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * "Removing ABC-123 (to J150401) hides 5 systems and 6 connections", or
 * "… takes only the connection to J150401" when no system goes. Before an
 * end is kept (no home reached), it asks which. Correcting a founding
 * signature (spec #100 §8) reads "Pointing ABC-123 at ‹new› instead of
 * ‹old› …" or "Setting ABC-123 (to ‹old›) back to unknown …".
 */
export function removalHeadline(
  p: RemovalPreview,
  nameOf: (id: number) => string,
): string {
  if (p.keep && p.keep.kept === null) {
    const [a, b] = p.keep.ends.map(nameOf);
    return `Neither ${a} nor ${b} reaches a home: keep which end?`;
  }
  const to = nameOf(p.to);
  if (p.paste && !p.sig_id) {
    const what = `${plural(p.paste.going.length, "missing signature")} in ${nameOf(p.from)}`;
    if (p.systems.length > 0) {
      return `Removing ${what} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
    }
    const only = p.connections.length > 0 ? `, only ${plural(p.connections.length, "connection")}` : "";
    return `Removing ${what} takes no systems${only}`;
  }
  const what = p.sig_id ? `${p.sig_id} (to ${to})` : `${nameOf(p.from)} ↔ ${to}`;
  const doing = !p.repoint
    ? `Removing ${what}`
    : p.repoint.to === null
      ? `Setting ${what} back to unknown`
      : `Pointing ${p.sig_id} at ${p.repoint.to_name ?? nameOf(p.repoint.to)} instead of ${to}`;
  if (p.systems.length === 0) {
    return `${doing} takes only the connection to ${to}`;
  }
  return `${doing} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
}

/**
 * The paste offer's second button, when some missing signatures take no
 * systems and others do: "Only ABC-123, taking no systems" or "Only the 2
 * taking no systems". `null` when there is no such choice.
 */
export function sparingLabel(paste: PastePreview | null): string | null {
  const sparing = paste?.sparing;
  if (!sparing || sparing.length === 0) return null;
  const which = sparing.length === 1 ? `${sparing[0]},` : `the ${sparing.length}`;
  return `Only ${which} taking no systems`;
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

/** One of the question's chips: its label and the alternative it names. */
export interface RemovalChip {
  label: string;
  choice: RemovalChoice;
}

/** What the cascade removal question says and offers (spec #316 §13). */
export interface RemovalQuestionText {
  /** Asks with the verb: "Remove 4 systems?", "Point ABC-123 at X?" */
  message: string;
  /** The preview: what goes, pins left alone, characters inside. */
  detail: string;
  /** Names the result: "Remove", "Point at ‹X›", "Set back to unknown". */
  verb: string;
  /** The verb's label while it runs. */
  busyVerb: string;
  /** The alternatives, if there is more than one. */
  chips: RemovalChip[];
  /** The alternative the preview shows, or `null` before one is chosen. */
  chosen: RemovalChoice | null;
}

export function removalQuestion(
  p: RemovalPreview,
  nameOf: (id: number) => string,
  characters: PresenceEntry[],
): RemovalQuestionText {
  const chips = removalChips(p, nameOf);
  const chosen: RemovalChoice | null = p.keep
    ? p.keep.kept === null
      ? null
      : { Keep: p.keep.kept }
    : chips.length > 0 && p.paste
      ? { Paste: p.paste.scope }
      : "Remove";
  const asked = { chips, chosen };
  if (p.keep && p.keep.kept === null) {
    const [a, b] = p.keep.ends.map(nameOf);
    return {
      message: `Remove ${a} ↔ ${b}?`,
      detail: "Neither end reaches a home: keep one.",
      verb: "Remove",
      busyVerb: "Removing…",
      ...asked,
    };
  }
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
      ...asked,
    };
  }
  if (p.repoint) {
    const to = p.repoint.to_name ?? nameOf(p.repoint.to);
    return {
      message: `Point ${sig} at ${to}?`,
      detail,
      verb: `Point at ${to}`,
      busyVerb: "Pointing…",
      ...asked,
    };
  }
  const what =
    p.systems.length > 0
      ? plural(p.systems.length, "system")
      : p.paste
        ? plural(p.paste.going.length, "missing signature")
        : (p.sig_id ?? `the connection to ${nameOf(p.to)}`);
  return { message: `Remove ${what}?`, detail, verb: "Remove", busyVerb: "Removing…", ...asked };
}

function removalChips(p: RemovalPreview, nameOf: (id: number) => string): RemovalChip[] {
  if (p.keep) {
    return p.keep.ends.map((end) => ({ label: `Keep ${nameOf(end)}`, choice: { Keep: end } }));
  }
  const sparing = sparingLabel(p.paste);
  if (sparing) {
    return [
      { label: "All missing", choice: { Paste: "All" } },
      { label: sparing, choice: { Paste: "OnlySparing" } },
    ];
  }
  return [];
}

/** Whether two alternatives are the same. */
export function sameChoice(a: RemovalChoice | null, b: RemovalChoice | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * The alternative the verb confirms: the chip picked here, while the
 * question still offers it (the preview follows it a push later), or else
 * the one the preview shows.
 */
export function chosenAlternative(
  q: RemovalQuestionText,
  picked: RemovalChoice | null,
): RemovalChoice | null {
  if (picked !== null && q.chips.some((c) => sameChoice(c.choice, picked))) return picked;
  return q.chosen;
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
 * When the cascade removal question attached to a control opens and closes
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
 * What a cascade removal question needs from the map it is in: Rust's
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
