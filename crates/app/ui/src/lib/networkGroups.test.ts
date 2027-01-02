import { describe, expect, it } from "vitest";
import type { MapEntry, OwnershipControls, PeersAcl, PeersGate } from "./bindings";
import { type NetworkGroupId, networkGroups, type NetworkShown } from "./networkGroups";
import { shownGroup } from "./panelGroups";

const map: MapEntry = {
  map_id: "m1",
  name: "Home chain",
  active: true,
  arrived: true,
  reachable_peers: 2,
  known_peers: 3,
  last_synced_at: null,
  refusal: null,
  gated: false,
  may_rename: true,
};
const gated: MapEntry = { ...map, gated: true };
const acl: PeersAcl = {
  owner: null,
  managers: null,
  on: true,
  characters: [],
  max: 1000,
  full: false,
  can_edit: false,
};
const gate: PeersGate = { policy: [], shown_as: [], acl };
const ownership: OwnershipControls = {
  is_owner: false,
  frozen: false,
  managers: [],
  candidates: [],
  previous_owner: null,
};

const groups = (shown: Partial<NetworkShown> = {}) =>
  networkGroups({ tor: { kind: "Ready" }, map, gate: null, ownership: null, badge: null, ...shown });
const ids = (shown: Partial<NetworkShown>) => groups(shown).map((g) => g.id);
/** What the list says under `id`. */
const value = (id: NetworkGroupId, shown: Partial<NetworkShown> = {}) =>
  groups(shown).find((g) => g.id === id)!.value;

describe("the Network menu's groups", () => {
  it("are Peers, Access and Integrations, in order, on a gated map", () => {
    expect(groups({ map: gated }).map((g) => g.title)).toEqual(["Peers", "Access", "Integrations"]);
  });

  it("leave out Access on a map that isn't gated", () => {
    expect(ids({ map })).toEqual(["peers", "integrations"]);
  });

  it("are only Integrations with no maps", () => {
    expect(ids({ map: null })).toEqual(["integrations"]);
  });

  it("name the map over its peers", () => {
    expect(groups()[0].heading).toBe("Peers of Home chain");
  });
});

describe("the group that shows", () => {
  it("is the one picked last", () => {
    expect(shownGroup(groups({ map: gated }), "access")).toBe("access");
  });

  it("is Peers if Access was picked and the map isn't gated", () => {
    expect(shownGroup(groups({ map }), "access")).toBe("peers");
  });

  it("is Integrations with no maps", () => {
    expect(shownGroup(groups({ map: null }), "peers")).toBe("integrations");
  });
});

describe("a group's state in the list", () => {
  it("is the peer count for Peers, in trouble while a peer won't sync", () => {
    expect(value("peers")).toEqual({ text: "2/3 peers", trouble: false });
    expect(value("peers", { map: { ...map, refusal: { kind: "NewerEpoch" } } })).toEqual({
      text: "2/3 peers",
      trouble: true,
    });
  });

  it("is whether the ACL is on for Access, once that has arrived", () => {
    const access = (gate: PeersGate | null) => value("access", { map: gated, gate, ownership });
    expect(access(gate)).toEqual({ text: "ACL on", trouble: false });
    expect(access({ ...gate, acl: { ...acl, on: false } })?.text).toBe("ACL off");
    expect(access({ ...gate, acl: null })?.text).toBe("No ACL");
    expect(access(null)).toBeNull();
  });

  it("says for Access that the ownership forked, as trouble", () => {
    const frozen = { ...ownership, frozen: true };
    expect(value("access", { map: gated, gate, ownership: frozen })).toEqual({
      text: "Ownership forked",
      trouble: true,
    });
  });

  it("is how Tor is for Integrations while nothing is wrong", () => {
    expect(value("integrations")).toEqual({ text: "Tor connected", trouble: false });
    expect(value("integrations", { tor: { kind: "Bootstrapping", percent: 40 } })).toEqual({
      text: "Tor 40 %",
      trouble: false,
    });
  });

  it("is everything that is wrong for Integrations", () => {
    const badge = "EVE-Scout not reached";
    expect(value("integrations", { badge })).toEqual({ text: badge, trouble: true });
    expect(value("integrations", { badge, tor: { kind: "Failed", retrying_at: 0 } })).toEqual({
      text: "Tor offline, EVE-Scout not reached",
      trouble: true,
    });
  });
});
