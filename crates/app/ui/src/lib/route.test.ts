import { describe, expect, it } from "vitest";
import type { Destination, Destinations, RouteCounts, RouteSystem } from "./bindings";
import { ribbonText, squareColour, switchText, systemText } from "./route";

function system(changes: Partial<RouteSystem> = {}): RouteSystem {
  return {
    system_id: 30000144,
    system_name: "Perimeter",
    region: "The Forge",
    security: "0.9",
    class: "HS",
    space: "HighSec",
    entered: { kind: "Gate" },
    ...changes,
  };
}

const wormhole = (doubtful: boolean): RouteSystem["entered"] => ({
  kind: "Connection",
  id: "30000144:31000007",
  sig_id: null,
  size: null,
  mass: null,
  doubtful,
  estimate: null,
});

const J105443 = { system_name: "J105443", region: "A-R00001", security: "-1.0", class: "C1" };

describe("a system on the route", () => {
  it("is named with its security and region", () => {
    expect(systemText(system())).toBe("Perimeter (0.9), The Forge");
    const kino = { system_name: "Kino", security: "-1.0", class: "Pochven", region: "Pochven" };
    expect(systemText(system({ ...kino, space: "NullSec" }))).toBe("Kino (-1.0), Pochven");
  });

  it("is named with its class in J-space, where every security is the same", () => {
    expect(systemText(system({ ...J105443, space: "JSpace" }))).toBe("J105443 (C1), A-R00001");
    const thera = { system_name: "Thera", class: "Thera", region: "G-R00031" };
    expect(systemText(system({ ...thera, space: "JSpace" }))).toBe("Thera, G-R00031");
  });

  it("says when it is entered through a connection, and whether that is doubtful", () => {
    expect(systemText(system({ entered: wormhole(false) }))).toBe(
      "Perimeter (0.9), The Forge, through a connection",
    );
    expect(systemText(system({ entered: wormhole(true) }))).toBe(
      "Perimeter (0.9), The Forge, through a doubtful connection",
    );
  });

  it("has its name alone when nothing else is known", () => {
    expect(systemText(system({ security: null, region: null, class: null }))).toBe("Perimeter");
  });

  it("has its class's colour, or without a class its security's", () => {
    expect(squareColour(system())).toBe("var(--class-hs, var(--class-unknown))");
    expect(squareColour(system({ ...J105443, space: "JSpace" }))).toBe(
      "var(--class-c1, var(--class-unknown))",
    );
    expect(squareColour(system({ class: null, space: "LowSec" }))).toBe(
      "var(--class-ls, var(--class-unknown))",
    );
    expect(squareColour(system({ class: null, space: "NullSec" }))).toBe(
      "var(--class-ns, var(--class-unknown))",
    );
    expect(squareColour(system({ class: null, space: "JSpace" }))).toBe("var(--class-unknown)");
  });
});

const jumps = (jumps: number): RouteCounts => ({
  jumps,
  high_sec: jumps,
  low_sec: 0,
  null_sec: 0,
  j_space: 0,
});

describe("the ribbon", () => {
  const start = { system_id: 30000142, system_name: "Jita", character: null };
  const text = (
    line: Partial<Destination>,
    doubtful = false,
    from: Destinations["start"] = start,
  ) => {
    const amarr = { system_name: "Amarr", is_start: false, main: null, doubtful: null };
    return ribbonText({ ...amarr, ...line }, doubtful, from);
  };

  it("says from where to where, and the jumps of the route shown", () => {
    const line = { main: jumps(11), doubtful: jumps(1) };
    expect(text(line)).toEqual({ title: "Jita → Amarr", says: "11 jumps" });
    expect(text(line, true)).toEqual({
      title: "Jita → Amarr",
      says: "1 jump through a doubtful connection",
    });
  });

  it("says that there is no route", () => {
    expect(text({})).toEqual({ title: "Jita → Amarr", says: "no route" });
  });

  it("says that you are there", () => {
    const here = { system_name: "Jita", is_start: true, main: jumps(0) };
    expect(text(here)).toEqual({ title: "Jita", says: "you are here" });
  });

  it("asks for a system with no start", () => {
    expect(text({}, false, null)).toEqual({
      title: "Amarr",
      says: "Select a system to see routes.",
    });
  });

  it("offers the other route by its jumps", () => {
    expect(switchText({ jumps: jumps(1), doubtful: true })).toBe(
      "Show 1 jump through a doubtful connection",
    );
    expect(switchText({ jumps: jumps(11), doubtful: false })).toBe(
      "Show 11 jumps without a doubtful connection",
    );
  });
});
