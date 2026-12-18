/**
 * Words for "Leads to" (spec #100 §5.2): when several connections to the
 * named system have their end open, the member picks one of them or a new
 * hole. Rust finds them (ADR 0008); this only words each one. The pick is
 * a follow-up question with a list option per hole (spec #316 §17.2).
 */
import { agoText } from "./ago";
import type { ConnectionPick, OpenConnection } from "./bindings";

/** One list option of the chooser: picking it answers the question. */
export interface HoleChoice {
  label: string;
  pick: ConnectionPick;
}

/** The chooser's message. */
export function whichHoleQuestion(systemName: string): string {
  return `Which hole leads to ${systemName}?`;
}

/** The chooser's options: each open hole, then a new one. */
export function holeChoices(holes: readonly OpenConnection[], now: number): HoleChoice[] {
  return [
    ...holes.map((hole) => ({
      label: openConnectionText(hole, now),
      pick: { kind: "Existing", connection_id: hole.connection_id } as const,
    })),
    { label: "A new hole", pick: { kind: "New" } },
  ];
}

/** `N062 · far side XYZ-987 · first seen 3 h ago`, leaving out the unknown. */
export function openConnectionText(hole: OpenConnection, now: number): string {
  return [
    hole.hole_type,
    hole.far_sig_id === null ? null : `far side ${hole.far_sig_id}`,
    `first seen ${agoText(hole.first_seen, now)}`,
  ]
    .filter((p) => p !== null)
    .join(" · ");
}
