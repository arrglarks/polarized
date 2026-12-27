import { beforeEach, describe, expect, test, vi } from "vitest";
import type { ConnectionLine, UnknownSystem, WormholeLine } from "./bindings";
import type { Hole } from "./systemWormholes";
import { wormholeEdits } from "./wormholeEdits";

const MAP = "map-1";
const JITA = 30000142;

/** The commands Rust was sent, as `[command, arguments]`. */
let sent: [string, unknown][];

beforeEach(() => {
  sent = [];
  const invoke = async (command: string, args: unknown) => {
    sent.push([command, args]);
    return null;
  };
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
});

function connection({ sig = null as string | null, collapsed = false } = {}): Hole {
  const near = { system: JITA, sig_id: sig } as WormholeLine;
  const far = { system: 31000001, sig_id: null } as WormholeLine;
  const line = { id: "c1", collapsed, a_wormhole: near, b_wormhole: far } as ConnectionLine;
  return { kind: "connection", line, near, far };
}

const unknown: Hole = { kind: "unknown", unknown: { system: JITA, sig_id: "ABC-123" } as UnknownSystem };

describe("a connection's edits write to the connection", () => {
  test.each([
    ["with a signature here", connection({ sig: "ABC-123" })],
    ["without one", connection()],
  ])("%s", async (_, hole) => {
    const edits = wormholeEdits(MAP, hole)!;
    await edits.setSize("L");
    await edits.setSize(null);
    await edits.setEol("Eol1h");
    await edits.setEol(null);
    await edits.setMass("Reduced");
    await edits.setMass(null);
    await edits.markCollapsed!();
    const to = { mapId: MAP, connection: "c1" };
    expect(sent).toEqual([
      ["set_connection_size", { ...to, size: "L" }],
      ["set_connection_size", { ...to, size: null }],
      ["report_eol", { ...to, stage: "Eol1h" }],
      ["clear_eol", to],
      ["report_mass", { ...to, mass: "Reduced" }],
      ["clear_mass", to],
      ["mark_collapsed", to],
    ]);
  });

  test("its far system gives its class, so that can't be set", () => {
    expect(wormholeEdits(MAP, connection())!.setClass).toBeNull();
  });
});

test("an unknown system's edits write to its signature, and it can't be collapsed", async () => {
  const edits = wormholeEdits(MAP, unknown)!;
  await edits.setClass!("C3");
  await edits.setClass!(null);
  await edits.setSize("XL");
  await edits.setSize(null);
  await edits.setEol("Eol4h");
  await edits.setEol(null);
  await edits.setMass("Critical");
  await edits.setMass(null);
  const to = { mapId: MAP, systemId: JITA, sigId: "ABC-123" };
  expect(sent).toEqual([
    ["set_signature_class", { ...to, targetClass: "C3" }],
    ["set_signature_class", { ...to, targetClass: null }],
    ["set_signature_size", { ...to, size: "XL" }],
    ["set_signature_size", { ...to, size: null }],
    ["report_signature_eol", { ...to, stage: "Eol4h" }],
    ["clear_signature_eol", to],
    ["report_signature_mass", { ...to, mass: "Critical" }],
    ["clear_signature_mass", to],
  ]);
  expect(edits.markCollapsed).toBeNull();
});

test("a wormhole that isn't settled or shown has no edits", () => {
  expect(wormholeEdits(MAP, { kind: "conflict", claimants: [] })).toBeNull();
  expect(wormholeEdits(MAP, { kind: "removed" })).toBeNull();
});
