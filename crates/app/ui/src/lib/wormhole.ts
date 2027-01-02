/**
 * How a connection's estimate reads at a given moment. Rust resolves the
 * estimate into absolute times (ADR 0008); the UI only compares them with
 * its own clock, so time passing never needs a push.
 */
import type {
  EolReport,
  EolStage,
  EstimateTimes,
  MassReport,
  MassState,
  Size,
} from "./bindings";
import type { Shown } from "./unknown";

/**
 * A wormhole's line on the map: a connection's (`ConnectionLine`), or the
 * line to an unknown system (`UnknownSystem`), which is never collapsed.
 */
export type Lifeline = {
  collapsed?: boolean;
  estimate: EstimateTimes | null;
  reported: { mass: Pick<MassReport, "mass"> | null };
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

/**
 * The short text for a connection's line at `now`. A fresh hole shows no
 * lifetime: a countdown to EOL handing over to one to expiry read as an EOL
 * reset (#179). At EOL it counts down to expiry, then says likely expired.
 * The panels show the size elsewhere: the connection panel with each hole
 * type's facts, the unknown system panel in its own row. On the map,
 * `lineLabel` puts it first.
 */
export function connectionLabel(line: Lifeline, now: number): string {
  const state = lifeState(line, now);
  if (state === "collapsed") return "collapsed";
  const parts: string[] = [];
  const e = line.estimate;
  if (e !== null) {
    if (state === "eol4h" || state === "eol1h") {
      parts.push(`EOL · ${countdown(e.expires_at - now)}`);
    } else if (state === "expired") {
      parts.push("likely expired");
    }
  }
  const mass = line.reported.mass;
  if (mass !== null) parts.push(MASS[mass.mass]);
  return parts.join(" · ");
}

/**
 * A line's label on the map at `now`, for a connection or the line to an
 * unknown system: the ⚠ `mark` (see `warningMark`), then its size when
 * known (#153), in the inferred style (italic with a dotted underline)
 * when Rust inferred it (#258, #259), then the `rest` as `connectionLabel`
 * reads in a panel. Rust sends no size once collapsed. `null` when there
 * is nothing to show, so the line has no label.
 */
export function lineLabel(
  line: Lifeline & { size_inferred: boolean; warning: boolean },
  now: number,
  { conflict = false }: { conflict?: boolean } = {},
): LineText | null {
  const size = line.size === null ? null : { text: line.size, inferred: line.size_inferred };
  return lineText(warningMark({ conflict, warning: line.warning }), size, connectionLabel(line, now));
}

/** What a line's label on the map says, in this order. */
export interface LineText {
  mark: string;
  size: Shown | null;
  rest: string;
  /** PROTOTYPE #805 */
  sig?: { sig: string; back: string | null };
}

function lineText(mark: string, size: Shown | null, rest: string): LineText | null {
  return mark === "" && size === null && rest === "" ? null : { mark, size, rest };
}

/** Mass left, as a wormhole's row says it. */
export const MASS_LEFT: Record<MassState, string> = { Reduced: "<50%", Critical: "<10%" };

/** Time left at end of life: whole hours, or minutes under an hour. */
function timeLeft(ms: number): string {
  const minutes = Math.floor(ms / 60_000);
  return minutes >= 60 ? `${Math.floor(minutes / 60)}h` : `${minutes}m`;
}

/**
 * How a wormhole's closed row ends in the System panel (spec #585 W8): its
 * size, the time left at end of life and its mass, as `L · 3h · <50%`, short
 * enough to leave the far system's name its room. An expired or collapsed
 * one says only that. `life` gives the colour. The tooltip says it in full,
 * with `connectionLabel`. An unknown system also expires at its own
 * `expires_at`, which it has with no estimate too.
 */
export function shortState(
  line: Lifeline & { size_inferred: boolean; expires_at?: number },
  now: number,
): { life: LifeState; size: Shown | null; rest: string } {
  const gone = line.expires_at !== undefined && now >= line.expires_at;
  const life = gone ? "expired" : lifeState(line, now);
  if (life === "expired" || life === "collapsed") return { life, size: null, rest: life };
  const parts: string[] = [];
  if (line.estimate !== null && (life === "eol4h" || life === "eol1h")) {
    parts.push(timeLeft(line.estimate.expires_at - now));
  }
  const mass = line.reported.mass;
  if (mass !== null) parts.push(MASS_LEFT[mass.mass]);
  const size = line.size === null ? null : { text: line.size, inferred: line.size_inferred };
  return { life, size, rest: parts.join(" · ") };
}

/**
 * `lineLabel` as the web words it (#688 D23): with the short state of the
 * System panel's rows after the ⚠, as long labels cover more of the map. The
 * exact countdown is in the connection's panel.
 */
export function shortLabel(
  line: Lifeline & { size_inferred: boolean; warning: boolean },
  now: number,
  { conflict = false }: { conflict?: boolean } = {},
): LineText | null {
  const { size, rest } = shortState(line, now);
  return lineText(warningMark({ conflict, warning: line.warning }), size, rest);
}

/** A hole type's lifetime, as `24h` or `4h 30m`. */
export function lifetimeText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

/**
 * The warning under a type field when no hole type fits what is known
 * (#261, contradiction a), such as an `H296` entered in a C3.
 */
export const NO_TYPE_FITS = "No hole type fits what is known.";

/**
 * The warning under a Class or Size field whose hand-set value doesn't
 * count, because the hole type or the known far system gives `value`
 * (#261, contradiction b). The panel offers "Clear <handSet>" beside it.
 */
export function overriddenText(
  field: "Class" | "Size",
  handSet: string,
  value: string | null,
): string {
  return `${field} was set to ${handSet} by hand, but it is ${value ?? "something else"}.`;
}

/**
 * The ⚠ a map line leads with: one for a conflicting claim (spec #100 §9)
 * or a warning (#261), or both; none otherwise.
 */
export function warningMark(line: { conflict: boolean; warning: boolean }): string {
  return line.conflict || line.warning ? "⚠" : "";
}

/** An end-of-life stage as the game shows it: `EOL 4h` or `EOL 1h`. */
export function eolStageText(stage: EolStage): string {
  return stage === "Eol1h" ? "EOL 1h" : "EOL 4h";
}

/**
 * An EOL report for the reports list, `when` being its time as shown:
 * `EOL 4h reported 3 min ago`, ending `by EVE-Scout` when the import wrote
 * it for a scout's EOL.
 */
export function eolReportText(report: EolReport, when: string): string {
  return `${eolStageText(report.stage)} ${reportedText(when, report.by_eve_scout)}`;
}

/** When something was reported, `when` being the time as shown, and that the
 * import wrote it if it did. */
export function reportedText(when: string, byEveScout = false): string {
  return `reported ${when}${byEveScout ? " by EVE-Scout" : ""}`;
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

/** First seen's field as Unix ms, to commit it. Throws when the field
 * doesn't hold a whole date and time, so the field keeps it and shows why. */
export function firstSeenAt(text: string): number {
  const at = fromLocalInput(text);
  if (at === null) throw new Error("Enter a date and a time.");
  return at;
}

/** A `datetime-local` input value as Unix ms, or `null` if it isn't one. */
export function fromLocalInput(text: string): number | null {
  const m = /^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d)$/.exec(text);
  if (m === null) return null;
  const [y, mo, d, h, mi] = m.slice(1).map(Number);
  return new Date(y, mo - 1, d, h, mi).getTime();
}
