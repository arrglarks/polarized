# Shed history by re-basing into a new epoch, never by deleting

Automerge (crate 0.12.0) can't truncate history: deleted keys stay in every `save()`, and a peer that has been offline a long time can bring removed data back through sync. So a map's document is identified by its **map ID plus an epoch**, `Epoch { seq: u32, id: [u8; 16] }`, held beside the Automerge document rather than inside it. Peers sync only when both the map ID and the epoch match. The only way to shed history is a **re-base**: cut a fresh document from the current state under a new epoch. Pruning happens only during a re-base, by leaving items out of the snapshot, never by deleting them inside a document. We considered deleting collapsed connections in place. It saves no space, because deleted data stays in history, and a straggler's sync can resurrect it. True truncation doesn't exist in Automerge. See [Research: Automerge history, compaction and snapshot cost](https://github.com/arrglarks/polarized/issues/15).

## Consequences

- The M0 document has **no delete operation for connections or systems**. Signatures keep `remove`, because removing a signature is a domain event and not pruning.
- **Only the map's creator initialises the document** (`MapDocument::create`). Joiners start with `MapDocument::empty` and refuse edits until the first sync arrives, because independently created root objects conflict and edits vanish. The same applies inside a new epoch: one member cuts it and the others load it.
- To make future pruning rules possible, M0 records facts once: `first_seen` and `collapsed_at` on connections, `added_at` on systems. It stores no "last touched" or "last seen" stamps.
- **Churn stays out of the document**: estimates are calculated on read, presence and per-member view state never go in, and reported state is written only when a member reports something.
- M0 exposes `heads()` and reading the map's state at given heads, so a straggler's edits made after a cut can later be replayed at domain level into the new epoch. Replay, the winner rule for concurrent cuts (both cuts get the same `seq` and differ by `id`), and the pruning rules themselves are M4.
- Revocation uses the same mechanism: start a fresh document under a new map ID and secret, and carry the state over.
- Checking the identity before any sync bytes are exchanged is the job of `net`'s handshake. `core` only refuses a `load` whose ID doesn't match.
