# A cascade removal hides its subtree; only a re-base drops it

When a signature claimed by a connection's wormhole (on either end) is removed, everything beyond that connection that no home still reaches goes with it (see [Decide: the boundary of a root signature's subtree](https://github.com/arrglarks/polarized/issues/65)). The signature itself is deleted, as any signature removal is, but each system and connection in the subtree the user confirmed gets a **`removed_at` time** (last writer wins). It is left out of the view and dropped at the next re-base. Nothing else is deleted. This applies ADR 0002 rather than amending it: pruning still happens only by leaving items out of a re-base. See [Decide: how a cascade removal works (hide, delete in place, or re-base)](https://github.com/arrglarks/polarized/issues/64) and [Research: concurrent deletes and late writes in the map document's key layout](https://github.com/arrglarks/polarized/issues/63).

## Considered options

- **Delete in place** (amending ADR 0002): saves no bytes, because only a re-base shrinks `save()`. Any field written concurrently survives as an invisible orphan. A connection comes back whole, stripped of its wormholes, whenever anyone sets its `first_seen`. Orphans also re-attach when the same ID is added again.
- **Re-base on every removal**: re-base, straggler replay and the winner rule for concurrent cuts are all M4. A routine user action would start a new epoch each time, and members still on the old epoch would be refused until they caught up.
- **Mark only the root connection and work out the subtree on read** (like unknown systems, ADR 0009): what disappears could drift from what the user confirmed, because a concurrent edit can keep part of it reachable. A later jump into a hidden system would also bring back everything beyond it, stale.

## Consequences

- The removed set is **fixed when the user confirms it**: one `removed_at` per system and per connection, root connection included. Marks merge field by field like any other edit.
- **Signatures in removed systems are kept**, hidden with their system. A paste after a later visit offers to remove the ones that are gone.
- **Adding a removed item again clears its mark.** A system comes back with its label, notes, pin and signatures; its other removed connections stay hidden. A connection is written as a new one: fresh `first_seen`, with its wormholes and its EOL, mass and collapsed reports cleared, because it is a new hole.
- `removed_at` records no author. The M4 re-base leaves removed items out of the new epoch.
- **Concurrent edits** (see [Decide: concurrent edits inside a subtree being removed](https://github.com/arrglarks/polarized/issues/66)): an edit made to a marked item without seeing the mark stays hidden behind it. A connection is shown only if neither end is marked, which is worked out on read and only ever hides edges. An unmarked system left without visible connections shows as an island. A mapped jump clears the marks on both systems it connects, and on the connection itself. A system on the home list always shows.
