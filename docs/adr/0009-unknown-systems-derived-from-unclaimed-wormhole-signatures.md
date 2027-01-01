# Unknown systems are derived from unclaimed wormhole signatures, not stored

An **unknown system** is never stored in the map. It is worked out on read: one exists for every signature in the Wormhole group whose sig ID no wormhole on that system's side has claimed of a connection on the map, in a hidden chain or not (a removed connection's claim lapses, ADR 0011), and it is identified by that signature's key (system plus sig ID). We considered storing it as its own entity, so that a connection end could be "a system or an unknown". Resolving one would then mean re-keying a connection, which in Automerge is a delete plus a create and goes against ADR 0002, and two members could resolve the same unknown system to different systems. Deriving it keeps a `ConnectionId` as two real systems and gives nothing to merge: resolving is just adding the ordinary connection and claiming the signature for its wormhole. See [Decide: is an unknown system stored in the map or derived from wormhole signatures](https://github.com/arrglarks/polarized/issues/70) and the Tripwire research behind it.

## Consequences

- What a member sees on a wormhole before anyone jumps through it (hole type, end-of-life report, mass report) is recorded **on the wormhole signature**, and carried over to the connection when the unknown system is resolved. The signature's `created_at` serves as first seen until then.
- Removing the signature removes its unknown system; there is nothing else to clean up.
- A connection mapped from a jump has no sig IDs, so its signatures show up as unknown systems until they are claimed for it. Claiming must be part of the feature.
