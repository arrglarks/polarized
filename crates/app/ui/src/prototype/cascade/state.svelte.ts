/**
 * PROTOTYPE (#67), throwaway: which confirmation variant is shown, and the
 * removal waiting for the user to confirm it.
 *
 * Every signature removal (the × on a row, or the paste offer's Remove)
 * goes through `requestRemoval`. If none of the signatures is claimed by a
 * connection, it is removed at once as today. Otherwise the variant decides
 * how the user sees and confirms the cascade.
 */
import { invoke } from "@tauri-apps/api/core";
import { commands, type MapId, type MapView } from "../../lib/bindings";
import type { Preview } from "./mock";

/**
 * The map as last pushed, and the connection whose signature row the mouse
 * is over: the panel names where each wormhole leads, and the map lights
 * that connection up.
 */
export const where = $state({
  view: null as MapView | null,
  hover: null as string | null,
});

/** The connection claiming `sigId` in `system`, and the system at its far end. */
export function leadsTo(system: number, sigId: string) {
  const v = where.view;
  if (!v) return null;
  const line = v.connections.find(
    (c) =>
      (c.a === system && c.a_wormhole.sig_id === sigId) ||
      (c.b === system && c.b_wormhole.sig_id === sigId),
  );
  if (!line) return null;
  const farId = line.a === system ? line.b : line.a;
  const far = v.systems.find((s) => s.id === farId);
  const farHole = line.a === system ? line.b_wormhole : line.a_wormhole;
  return { line, far, farHole };
}

export type Variant = "A" | "B" | "C";

export const VARIANTS: { key: Variant; name: string }[] = [
  { key: "A", name: "Inline in the panel, words only" },
  { key: "B", name: "Dialog with a checklist + highlighted map" },
  { key: "C", name: "Preview on the map, then undo" },
];

function initialVariant(): Variant {
  const v = new URLSearchParams(location.search).get("variant");
  return v === "A" || v === "B" ? v : "C";
}

export type Pending = {
  mapId: MapId;
  systemId: number;
  /** Every signature asked for, plain ones included. */
  sigIds: string[];
  from: "hand" | "paste";
  preview: Preview;
};

export const proto = $state({
  variant: initialVariant() as Variant,
  pending: null as Pending | null,
  /** The last removal that can be undone (variants B and C). */
  undo: null as { text: string; at: number } | null,
  /** A one-line outcome shown after a removal (variant A). */
  after: null as string | null,
});

export function setVariant(v: Variant) {
  proto.variant = v;
  proto.pending = null;
  proto.undo = null;
  proto.after = null;
  const url = new URL(location.href);
  url.searchParams.set("variant", v);
  history.replaceState(null, "", url);
}

export function isEmpty(p: Preview): boolean {
  return p.systems.length === 0;
}

export async function requestRemoval(
  mapId: MapId,
  systemId: number,
  sigIds: string[],
  from: "hand" | "paste",
) {
  const preview = await invoke<Preview>("prototype_preview", { systemId, sigIds });
  proto.after = null;
  if (preview.roots.length === 0) {
    await commands.removeSignatures(mapId, systemId, sigIds);
    return;
  }
  const pending = { mapId, systemId, sigIds, from, preview };
  // B: an empty subtree takes only the hole itself, so no dialog: remove
  // and offer undo.
  if (proto.variant === "B" && isEmpty(preview)) {
    await apply(pending, sigIds);
    return;
  }
  proto.pending = pending;
}

/** Removes `sigIds` (default: everything pending) and forgets the pending one. */
export async function confirm(sigIds?: string[]) {
  const p = proto.pending;
  if (!p) return;
  proto.pending = null;
  await apply(p, sigIds ?? p.sigIds);
}

async function apply(p: Pending, sigIds: string[]) {
  const preview =
    sigIds.length === p.sigIds.length
      ? p.preview
      : await invoke<Preview>("prototype_preview", { systemId: p.systemId, sigIds });
  if (sigIds.length === 0) return;
  await commands.removeSignatures(p.mapId, p.systemId, sigIds);
  const text = outcomeText(sigIds, preview);
  if (proto.variant === "A") {
    proto.after = text;
  } else {
    proto.undo = { text, at: Date.now() };
  }
}

export function cancel() {
  proto.pending = null;
}

export async function undo() {
  proto.undo = null;
  await invoke("prototype_undo");
}

export function plural(n: number, one: string, many = one + "s"): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function outcomeText(sigIds: string[], p: Preview): string {
  const sigs = plural(sigIds.length, "signature");
  if (p.systems.length === 0) {
    return p.roots.length > 0
      ? `Removed ${sigs} and ${plural(p.connections.length, "connection")}`
      : `Removed ${sigs}`;
  }
  return `Removed ${sigs}, ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
}
