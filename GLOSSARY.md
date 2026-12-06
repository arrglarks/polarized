# Polarized

A desktop wormhole mapper for EVE Online where every member keeps a full copy of a shared map and syncs with other members peer-to-peer over Tor.

## Maps and space

**Map**:
The shared document a group of members edits together; it comes into being with one invite and its map secret.
_Avoid_: Chain (when meaning the whole map), board, document

**Epoch**:
One continuous history of a map. A new epoch starts from a snapshot of the map's current state, and members on different epochs of a map don't sync with each other.
_Avoid_: Generation, version

**Re-base**:
Starting a new epoch of a map from its current state, possibly leaving pruned systems and connections out.
_Avoid_: Reset, compaction (compaction means tidying a member's local saved copy, not changing the history)

**Chain**:
A connected set of systems within a map, usually anchored at a home system. A map can hold several chains that aren't connected to each other.
_Avoid_: Map (when meaning one connected set)

**Home**:
A system the map's members live in. A map has a list of one or more homes, and chains are anchored at them.
_Avoid_: Pin, staging

**Pin**:
A mark that keeps a system on the map regardless of whether it's connected.
_Avoid_: Home

**Connection**:
The link between two systems through a wormhole pair. It is identified by the two systems, regardless of direction, and is marked collapsed rather than deleted when the hole dies.
_Avoid_: Edge, link, jump

**Wormhole**:
One end of a connection: the in-game object in one system, with its own signature and hole type (e.g. `H296` on one side, `K162` on the other).
_Avoid_: Hole when it is ambiguous with Connection (otherwise "hole" is an accepted short form)

**Signature**:
A scannable site in a system, identified there by its sig ID (e.g. `ABC-123`); it may turn out to be a wormhole, data, relic, gas, combat or ore site.
_Avoid_: Sig ID when meaning the whole site, anomaly (that is a different scan group)

## Wormhole state

**Reported state**:
What a member saw in game and recorded, such as end of life or mass reduced, with when it was reported. It always takes precedence over an estimate.
_Avoid_: Status (ambiguous)

**Estimate**:
The expiry or end-of-life state worked out from first-seen time and the hole type's lifetime.
_Avoid_: Timer (when meaning the computed value)

**End of life (EOL)**:
The stage when a wormhole has roughly four hours or less left to live.

**Collapsed**:
The state of a connection whose wormholes no longer exist; the connection is kept on the map until it is pruned.
_Avoid_: Deleted, removed

## People and network

**Character**:
An EVE character logged in through SSO. One person often has several.
_Avoid_: Pilot, player, toon

**Member**:
One app installation that belongs to a map by holding its secret. It has one onion address and zero or more characters.
_Avoid_: User, player, pilot

**Peer**:
A member as seen from the network: the other end of a sync session.
_Avoid_: Node, client (when meaning a member)

**Presence**:
Which character is where, in which ship, and whether online. It is short-lived and never part of the map.
_Avoid_: Location (when meaning the shared, live state)
