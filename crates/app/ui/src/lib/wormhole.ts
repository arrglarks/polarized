/**
 * How a connection's estimate reads at a given moment. Rust resolves the
 * estimate into absolute times (ADR 0008); the UI only compares them with
 * its own clock, so time passing never needs a push.
 */
import type { EolStage, EstimateTimes, MassReport, MassState, Size } from "./bindings";

/**
 * A wormhole's line on the map: a connection's (`ConnectionLine`), or the
 * line to an unknown system (`UnknownSystem`), which is never collapsed.
 */
export type Lifeline = {
  collapsed?: boolean;
  estimate: EstimateTimes | null;
  reported: { mass: MassReport | null };
  /** The biggest ships it lets through, if known (`null` when collapsed). */
  size: Size | null;
};

/**
 * Where a connection is in its life at some moment: end of life comes in two
 * stages, EOL 4h then EOL 1h.
 */
export type LifeState =
  | "fresh"
  | "eol4h"
  | "eol1h"
  | "expired"
  | "collapsed"
  | "unknown";

export function lifeState(line: Lifeline, now: number): LifeState {
  if (line.collapsed) return "collapsed";
  const e = line.estimate;
  if (e === null) return "unknown";
  if (now >= e.expires_at) return "expired";
  if (now >= e.eol1h_at) return "eol1h";
  if (now >= e.eol4h_at) return "eol4h";
  return "fresh";
}

/** `n` as at least two digits: `7` -> `07`. */
function two(n: number): string {
  return String(n).padStart(2, "0");
}

/** `ms` left, as `3h 07m`, or `12m 05s` in the last hour. */
export function countdown(ms: number): string {
  const secs = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return h > 0 ? `${h}h ${two(m)}m` : `${m}m ${two(s)}s`;
}

const MASS: Record<MassState, string> = { Reduced: "reduced", Critical: "crit" };

/** On the map, a line shows its "EOL in" countdown only this close to EOL. */
const EOL_COUNTDOWN_MS = 4 * 60 * 60_000;

/**
 * The short text for a connection's line at `now`. On the map (`onMap`), a
 * line starts with its size when known (#153), and leaves out its "EOL in"
 * countdown while EOL is more than 4h off (#93). The panels always show the
 * countdown, and show the size elsewhere: the connection panel with each
 * hole type's facts, the unknown system panel in its own row.
 */
export function connectionLabel(
  line: Lifeline,
  now: number,
  { onMap = false }: { onMap?: boolean } = {},
): string {
  const state = lifeState(line, now);
  if (state === "collapsed") return "collapsed";
  const parts: string[] = [];
  if (onMap && line.size !== null) parts.push(line.size);
  const e = line.estimate;
  if (e !== null) {
    if (state === "fresh") {
      const left = e.eol4h_at - now;
      if (!onMap || left <= EOL_COUNTDOWN_MS) parts.push(`EOL in ${countdown(left)}`);
    } else if (state === "eol4h" || state === "eol1h") {
      parts.push(`EOL · ${countdown(e.expires_at - now)}`);
    } else {
      parts.push("likely expired");
    }
  }
  const mass = line.reported.mass;
  if (mass !== null) parts.push(MASS[mass.mass]);
  return parts.join(" · ");
}

/** A hole type's lifetime, as `24h` or `4h 30m`. */
export function lifetimeText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

/** An end-of-life stage as the game shows it: `EOL 4h` or `EOL 1h`. */
export function eolStageText(stage: EolStage): string {
  return stage === "Eol1h" ? "EOL 1h" : "EOL 4h";
}

/** A mass, as `3.3B kg` or `375M kg`. */
export function massText(kg: number): string {
  if (kg >= 1e9) return `${+(kg / 1e9).toFixed(2)}B kg`;
  if (kg >= 1e6) return `${+(kg / 1e6).toFixed(2)}M kg`;
  return `${kg} kg`;
}

/** `ms` as a `datetime-local` input value in local time, to the minute. */
export function toLocalInput(ms: number): string {
  const d = new Date(ms);
  return (
    `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}` +
    `T${two(d.getHours())}:${two(d.getMinutes())}`
  );
}

/** A `datetime-local` input value as Unix ms, or `null` if it isn't one. */
export function fromLocalInput(text: string): number | null {
  const m = /^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d)$/.exec(text);
  if (m === null) return null;
  const [y, mo, d, h, mi] = m.slice(1).map(Number);
  return new Date(y, mo - 1, d, h, mi).getTime();
}
