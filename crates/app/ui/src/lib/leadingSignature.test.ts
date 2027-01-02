import { describe, expect, test } from "vitest";
import type { ConnectionLine, SystemCard } from "./bindings";
import type { DrawnMap } from "./flow";
import { leadingSignatures } from "./leadingSignature";

const [HOME, NEXT] = [31000709, 31000007];

/** HOME and NEXT, joined by one connection with these signatures. */
function map({ home = null, next = null, others = [] }: { home?: string | null; next?: string | null; others?: string[] }): DrawnMap {
  const system = (id: number, name: string, ids: (string | null)[]) =>
    ({ id, name, signatures: ids.filter((s) => s !== null).map((sig_id) => ({ sig_id })) }) as SystemCard;
  const connection = {
    id: "c",
    a: NEXT,
    b: HOME,
    a_wormhole: { system: NEXT, sig_id: next },
    b_wormhole: { system: HOME, sig_id: home },
  } as ConnectionLine;
  return {
    homes: [HOME],
    systems: [system(NEXT, "J160941", [next]), system(HOME, "J114337", [home, ...others])],
    connections: [connection],
    unknowns: [],
    groups: [],
  };
}

describe("the signature that leads into a system (#805)", () => {
  test("is the one in the system the line comes from, whichever has the lower ID", () => {
    const signature = leadingSignatures(map({ home: "QKD-418", next: "ZTA-905" }));

    expect(signature("c", HOME)).toEqual({ text: "QKD", title: "QKD-418 in J114337 leads here" });
    expect(signature("c", NEXT)).toEqual({ text: "ZTA", title: "ZTA-905 in J160941 leads here" });
  });

  test("is written in full if another one in that system starts with the same letters", () => {
    const alike = map({ home: "RMV-277", next: "RMV-640", others: ["RMV-951", "ABC-277"] });

    expect(leadingSignatures(alike)("c", HOME)?.text).toBe("RMV-277");
    // One in another system doesn't count.
    expect(leadingSignatures(alike)("c", NEXT)?.text).toBe("RMV");
  });

  test("is none if it isn't known, though the one back is", () => {
    expect(leadingSignatures(map({ next: "ZTA-905" }))("c", HOME)).toBeNull();
  });

  test("is none for a line that isn't a connection's", () => {
    expect(leadingSignatures(map({ home: "QKD-418" }))(`unknown:${HOME}/QKD-418`, HOME)).toBeNull();
  });
});
