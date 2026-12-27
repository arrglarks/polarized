import { describe, expect, it } from "vitest";
import type { Destination, Destinations, RouteConnection, RouteCounts, RouteSystem } from "./bindings";
import { connectionText, legsOf, noteText, ribbonText, squareColour, switchText, systemText } from "./route";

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
    expect(switchText({ counts: jumps(1), doubtful: true })).toBe(
      "Show 1 jump through a doubtful connection",
    );
    expect(switchText({ counts: jumps(11), doubtful: false })).toBe(
      "Show 11 jumps without a doubtful connection",
    );
  });
});

describe("a route's legs", () => {
  const gate = (system_name: string) => system({ system_name });
  const hole = (system_name: string) => system({ system_name, entered: wormhole(false) });
  const jita = system({ system_name: "Jita", entered: null });
  /** Each leg as how it goes and where to. */
  const legs = (...systems: RouteSystem[]) =>
    legsOf(systems).map((leg) => [leg.kind === "gates" ? leg.text : leg.connection.id, leg.to]);

  it("are one for gates in a row and one for each connection", () => {
    expect(legs(jita, gate("Perimeter"), gate("Urlen"), hole("J105443"), hole("Rens"), gate("Frarn"))).toEqual([
      ["2 gates", "Urlen"],
      ["30000144:31000007", "J105443"],
      ["30000144:31000007", "Rens"],
      ["1 gate", "Frarn"],
    ]);
  });

  it("are none when the start is the destination", () => {
    expect(legs(jita)).toEqual([]);
  });
});

describe("a connection to fly through", () => {
  const H = 60 * 60 * 1000;
  const T0 = Date.UTC(2026, 11, 27, 12);
  const estimate = { eol4h_at: T0 + 20 * H, eol1h_at: T0 + 23 * H, expires_at: T0 + 24 * H };
  const text = (changes: Partial<RouteConnection>, now = T0) =>
    connectionText(
      { id: "1:2", sig_id: "ABC-123", size: null, mass: null, doubtful: false, estimate, ...changes },
      now,
    );

  it("has the signature to warp to, or says that there is none", () => {
    expect(text({})).toEqual({ sig: "ABC-123", life: "fresh", state: "" });
    expect(text({ sig_id: null, estimate: null })).toEqual({ sig: "No sig", life: "unknown", state: "" });
  });

  it("has its size and mass", () => {
    expect(text({ size: "L" }).state).toBe("L");
    expect(text({ size: "L", mass: "Reduced" }).state).toBe("L · reduced");
    expect(text({ mass: "Critical" }).state).toBe("crit");
  });

  it("counts down once it is at end of life", () => {
    const at = (now: number) => {
      const { life, state } = text({ size: "M", mass: "Critical" }, now);
      return [life, state];
    };
    expect(at(T0 + 20 * H - 1)).toEqual(["fresh", "M · crit"]);
    expect(at(T0 + 20 * H)).toEqual(["eol4h", "M · EOL · 4h 00m · crit"]);
    expect(at(T0 + 23.5 * H)).toEqual(["eol1h", "M · EOL · 30m 00s · crit"]);
    expect(at(T0 + 23.5 * H + 1000)).toEqual(["eol1h", "M · EOL · 29m 59s · crit"]);
    expect(at(T0 + 24 * H)).toEqual(["expired", "M · likely expired · crit"]);
  });
});

describe("a route's notes", () => {
  it("say what to know before flying it", () => {
    expect(noteText({ kind: "GateLock" })).toBe(
      "You may be locked to the gate you came into Zarzakh by.",
    );
    expect(noteText({ kind: "Standing", system_name: "Kino" })).toBe(
      "Kino needs standing to enter by gate.",
    );
  });
});
