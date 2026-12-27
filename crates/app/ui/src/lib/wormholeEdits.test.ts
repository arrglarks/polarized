import { beforeEach, describe, expect, test, vi } from "vitest";
import type { ConnectionLine, UnknownSystem, WormholeLine } from "./bindings";
import type { OnMap } from "./systemWormholes";
import { wormholeEdits } from "./wormholeEdits";

const MAP = "map-1";
const JITA = 30000142;
const FAR = 31000001;

/** The commands Rust was sent, as `[command, arguments]`. */
let sent: [string, unknown][];
/** What Rust answers. */
let answer: unknown;

beforeEach(() => {
  sent = [];
  answer = null;
  const invoke = async (command: string, args: unknown) => {
    sent.push([command, args]);
    return answer;
  };
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
});

function connection({ sig = null as string | null, farSig = null as string | null, collapsed = false } = {}): OnMap {
  const near = { system: JITA, sig_id: sig } as WormholeLine;
  const far = { system: FAR, sig_id: farSig } as WormholeLine;
  const line = { id: "c1", collapsed, a_wormhole: near, b_wormhole: far } as ConnectionLine;
  return { kind: "connection", line, near, far };
}

const unknown: OnMap = { kind: "unknown", unknown: { system: JITA, sig_id: "ABC-123" } as UnknownSystem };

describe("a connection's edits write to the connection", () => {
  test.each([
    ["with a signature here", connection({ sig: "ABC-123" })],
    ["without one", connection()],
  ])("%s", async (_, onMap) => {
    const edits = wormholeEdits(MAP, onMap)!;
    await edits.setSize("L");
    await edits.setSize(null);
    await edits.setEol("Eol1h");
    await edits.setEol(null);
    await edits.setMass("Reduced");
    await edits.setMass(null);
    await edits.setFirstSeen!(1_700_000_000_000);
    await edits.markCollapsed!();
    const to = { mapId: MAP, connection: "c1" };
    expect(sent).toEqual([
      ["set_connection_size", { ...to, size: "L" }],
      ["set_connection_size", { ...to, size: null }],
      ["report_eol", { ...to, stage: "Eol1h" }],
      ["clear_eol", to],
      ["report_mass", { ...to, mass: "Reduced" }],
      ["clear_mass", to],
      ["set_first_seen", { ...to, at: 1_700_000_000_000 }],
      ["mark_collapsed", to],
    ]);
  });

  test("its far system gives its class, so that can't be set", () => {
    expect(wormholeEdits(MAP, connection())!.setClass).toBeNull();
  });
});

test("an unknown system's edits write to its signature, and it has no first seen or collapse to set", async () => {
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
  expect(edits.setFirstSeen).toBeNull();
  expect(edits.markCollapsed).toBeNull();
});

describe("each side of a connection writes to its own end", () => {
  const onMap = connection({ sig: "ABC-123", farSig: "ZZZ-999" });

  test("its hole type", async () => {
    const { near, far } = wormholeEdits(MAP, onMap)!;
    expect(near.end).toEqual({ kind: "Connection", connection: "c1", system_id: JITA });
    expect(far!.end).toEqual({ kind: "Connection", connection: "c1", system_id: FAR });
    await near.setHoleType("B274");
    await far!.setHoleType("");
    expect(sent).toEqual([
      ["set_hole_type", { mapId: MAP, connection: "c1", systemId: JITA, holeType: "B274" }],
      ["set_hole_type", { mapId: MAP, connection: "c1", systemId: FAR, holeType: "" }],
    ]);
  });

  test("its signature, for the connection it is by then, answering with the one that took its place", async () => {
    const { near, far } = wormholeEdits(MAP, onMap)!;
    answer = "c2";
    expect(await near.claim!("DEF-456")("c1")).toBe("c2");
    await far!.claim!(null)("c2");
    expect(sent).toEqual([
      ["claim_signature", { mapId: MAP, connection: "c1", systemId: JITA, sigId: "DEF-456" }],
      ["claim_signature", { mapId: MAP, connection: "c2", systemId: FAR, sigId: null }],
    ]);
  });

  test("the class set by hand on its signature, if it has one", async () => {
    const { near, far } = wormholeEdits(MAP, onMap)!;
    await near.clearClass!();
    await far!.clearClass!();
    expect(sent).toEqual([
      ["set_signature_class", { mapId: MAP, systemId: JITA, sigId: "ABC-123", targetClass: null }],
      ["set_signature_class", { mapId: MAP, systemId: FAR, sigId: "ZZZ-999", targetClass: null }],
    ]);
    expect(wormholeEdits(MAP, connection())!.near.clearClass).toBeNull();
  });
});

test("an unknown system has one side: its signature, with a hole type to set", async () => {
  const { near, far } = wormholeEdits(MAP, unknown)!;
  expect(far).toBeNull();
  expect(near.claim).toBeNull();
  expect(near.end).toEqual({ kind: "Unknown", system_id: JITA, sig_id: "ABC-123" });
  await near.setHoleType("K162");
  expect(sent).toEqual([
    ["set_signature_hole", { mapId: MAP, systemId: JITA, sigId: "ABC-123", holeType: "K162" }],
  ]);
});

test("a wormhole that isn't settled or shown has no edits", () => {
  expect(wormholeEdits(MAP, { kind: "conflict", claimants: [] })).toBeNull();
  expect(wormholeEdits(MAP, { kind: "removed" })).toBeNull();
});
