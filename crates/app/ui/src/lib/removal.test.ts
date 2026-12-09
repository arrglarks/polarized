import { describe, expect, test } from "vitest";
import type { PresenceEntry, RemovalPreview } from "./bindings";
import { removalHeadline, removalNotes } from "./removal";

const A = 1;
const B = 2;
const C = 3;
const P = 4;
const names: Record<number, string> = {
  [A]: "J123555",
  [B]: "J150401",
  [C]: "J105443",
  [P]: "J222914",
};
const nameOf = (id: number) => names[id] ?? String(id);

function preview(extra: Partial<RemovalPreview> = {}): RemovalPreview {
  return {
    connection: `${A}:${B}`,
    from: A,
    to: B,
    sig_id: "ABC-123",
    systems: [B, C],
    connections: [`${A}:${B}`, `${B}:${C}`],
    lone_pins: [],
    keep: null,
    ...extra,
  };
}

function character(name: string, system_id: number | null): PresenceEntry {
  return {
    character_id: name.length,
    name,
    ours: false,
    online: true,
    system_id,
    system_name: null,
    ship_type_name: null,
    ship_name: null,
    last_heard_at: 0,
    stale: false,
  } as PresenceEntry;
}

describe("removalHeadline", () => {
  test("counts what goes, naming the signature and where it leads", () => {
    expect(removalHeadline(preview(), nameOf)).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections",
    );
    expect(
      removalHeadline(preview({ systems: [B], connections: [`${A}:${B}`] }), nameOf),
    ).toBe("Removing ABC-123 (to J150401) hides 1 system and 1 connection");
  });

  test("an empty set takes only the connection", () => {
    expect(
      removalHeadline(preview({ systems: [], connections: [`${A}:${B}`] }), nameOf),
    ).toBe("Removing ABC-123 (to J150401) takes only the connection to J150401");
  });

  test("a connection with no signature is named by its ends", () => {
    expect(removalHeadline(preview({ sig_id: null }), nameOf)).toBe(
      "Removing J123555 ↔ J150401 hides 2 systems and 2 connections",
    );
  });

  test("with no home reached, it asks which end to keep until one is chosen", () => {
    const asking = preview({
      systems: [],
      connections: [`${A}:${B}`],
      keep: { ends: [A, B], kept: null },
    });
    expect(removalHeadline(asking, nameOf)).toBe(
      "Neither J123555 nor J150401 reaches a home: keep which end?",
    );
    const keepingA = preview({ keep: { ends: [A, B], kept: A } });
    expect(removalHeadline(keepingA, nameOf)).toBe(
      "Removing ABC-123 (to J150401) hides 2 systems and 2 connections",
    );
  });
});

describe("removalNotes", () => {
  test("lists pins left alone and characters inside what goes", () => {
    const notes = removalNotes(preview({ lone_pins: [P] }), nameOf, [
      character("Ana", C),
      character("Bob", A),
      character("Cy", null),
    ]);
    expect(notes).toEqual(["J222914 stays alone, pinned", "Ana is inside J105443"]);
  });
});
