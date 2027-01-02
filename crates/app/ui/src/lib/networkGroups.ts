// The Network menu's groups (#796), and what its list says under each.
import type { MapEntry, OwnershipControls, PeersGate, TorState } from "./bindings";
import type { GroupValue, PanelGroup } from "./panelGroups";
import { peerCountText } from "./sharing";

export type NetworkGroupId = "peers" | "access" | "integrations";

/** What the groups' states are made of. */
export interface NetworkShown {
  tor: TorState;
  /** The active map, `null` with no maps. */
  map: MapEntry | null;
  /** How it is gated, and this member's say in its ownership; `null` until
   * they have arrived, too. */
  gate: PeersGate | null;
  ownership: OwnershipControls | null;
  /** Which feeds have failed (`feedsTrouble`). */
  feeds: string | null;
}

/** The groups there are: with no maps, only Integrations, and Access only for
 * a gated map. */
export function networkGroups(shown: NetworkShown): PanelGroup<NetworkGroupId>[] {
  const { map } = shown;
  const groups: PanelGroup<NetworkGroupId>[] = [];
  if (map) {
    groups.push({
      id: "peers",
      title: "Peers",
      heading: `Peers of ${map.name}`,
      value: { text: peerCountText(map), trouble: map.refusal !== null },
    });
    if (map.gated) groups.push({ id: "access", title: "Access", value: accessValue(shown) });
  }
  groups.push({ id: "integrations", title: "Integrations", value: integrationsValue(shown) });
  return groups;
}

function accessValue({ gate, ownership }: NetworkShown): GroupValue | null {
  if (ownership?.frozen) return { text: "Ownership forked", trouble: true };
  if (!gate) return null;
  // A map from before ACLs has none.
  if (!gate.acl) return { text: "No ACL", trouble: false };
  return { text: gate.acl.on ? "ACL on" : "ACL off", trouble: false };
}

/** Everything that is wrong, or else how Tor is. */
function integrationsValue({ tor, feeds }: NetworkShown): GroupValue {
  const { text, trouble } = torValue(tor);
  const wrong = [trouble ? text : null, feeds].filter((t) => t !== null);
  return wrong.length > 0 ? { text: wrong.join(", "), trouble: true } : { text, trouble: false };
}

function torValue(tor: TorState): GroupValue {
  switch (tor.kind) {
    case "Failed":
      return { text: "Tor offline", trouble: true };
    case "Bootstrapping":
      return { text: `Tor ${tor.percent} %`, trouble: false };
    case "Ready":
      return { text: "Tor connected", trouble: false };
  }
}
