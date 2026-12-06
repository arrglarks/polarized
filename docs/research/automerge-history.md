# Automerge history, compaction and snapshot cost

Research for #15. It feeds #8 (what the M0 document structure must allow for compaction and pruning).

**Versions checked:** Rust crate `automerge` **0.12.0** (released 2026-09-16, source read from crates.io), and `@automerge/automerge` **3.5.0** (the JS/wasm build of the same Rust core, released the same day) for the experiment. Sync-layer reference: `samod-core` 0.16.0 (the Rust automerge-repo).

## Short answer

- **History is never dropped.** A saved document always holds every change ever made, including overwritten values and deleted keys. No API truncates or squashes history in 0.12.0, and none is planned on a date.
- **`save()` compacts the encoding, not the content.** It writes the whole history in a compressed columnar format, about 5× smaller than the sum of the raw changes. Its size still grows linearly with the number of changes, whatever the current state looks like.
- **The only way to shed history is a new document.** Build it from the current state. A peer still on the old document must not sync into the new one: if it does, the old history comes back in full and the two copies of each object conflict. So a "reset" needs a new document identity (an epoch) at the app level, and old-epoch peers have to be migrated, not merged.
- **Deleting a map key or marking a connection collapsed costs about the same in `save()`.** Deleted data stays in history. Deleting only shrinks the live state, and so the size of the next snapshot.
- **A long-offline peer costs roughly the bytes of the changes it lacks,** plus a Bloom filter of about 1.25 bytes per change since the last sync. The exchange takes about 2 round trips. If it lacks more than a third of all changes, or has nothing, the sender sends the whole `save()` in one message instead.

## 1. How history is stored

- Every change is a node in a hash-linked graph like git's. A change's hash is "the SHA256 hash of the binary representation of the change", and it names its dependencies by hash. ([binary format spec](https://automerge.org/automerge-binary-format-spec/))
- There are two on-disk forms. A **change chunk** holds one change. A **document chunk** is what `save()` writes, and the spec says "A document always contains a complete history of changes". In a document chunk, ops are stored "with successors". A delete is stored by "appending the operation ID of the delete operation to the successors of the operation creating the data to be deleted". So the deleted value itself stays in the file. (same spec)
- Loading a document re-derives every change hash and checks it against the stored heads, so the full history is needed to load a document at all. (same spec; `Automerge::load` versus `load_unverified_heads` in `src/automerge.rs`)
- Automerge 3 (JS 3.x, crate 0.7 and later) keeps the history compressed in memory too. The Automerge 3 announcement reports more than 10× less memory, and one document that "hadn't loaded after 17 hours loading in 9 seconds". The file format is unchanged from Automerge 2. ([Automerge 3.0 blog](https://automerge.org/blog/automerge-3/)) Hexane v1 (July 2026) made the columnar engine 2–9× faster, but it does not discard anything. ([July '26 update](https://automerge.org/blog/2026-july/))

## 2. `save()` and incremental saves

The API in crate 0.12.0 (`src/automerge.rs`, `src/autocommit.rs`):

| Call | What it writes |
|---|---|
| `save()` | The whole document (all history) as one compressed columnar document chunk ("Save the entirety of this document in a compact form") |
| `save_nocompress()` | The same without the DEFLATE pass |
| `save_after(heads)` / `AutoCommit::save_incremental()` | The raw change chunks since the given heads, or since the last save. "The output of this will not be a compressed document format, but a series of individual changes." |
| `load_incremental(bytes)` | Appends change chunks or document chunks to a loaded document |
| `fork_at(heads)`, `diff(before, after)`, `hydrate(Some(heads))` | Time travel. These need the old history, which is why it is kept |
| `bundle()`, `fragments()` | Experimental and hidden from the docs. They encode a *set* of changes in compressed form (the groundwork for Sedimentree). Not for production. |
| `rescue(bytes)` | New: a best-effort recovery of the *current value* of a corrupt document. It "does not preserve the original change graph." |

**Compaction in practice is a storage pattern, not a history operation.** automerge-repo appends each incremental change under its own key. Now and then it writes a full `save()` snapshot keyed by the heads, then deletes only the incrementals that snapshot includes, so concurrent processes stay safe. ([storage docs](https://automerge.org/docs/reference/under-the-hood/storage/)) In samod-core 0.16.0, compaction runs when more than 10 new changes or more than 10 chunks are on disk (`actors/document/on_disk_state.rs`).

### Measured growth (experiment)

The workload is shaped like our map. Each tick is one change by one actor:
- 30%: add a connection (a deterministic `min-max` id, 9 fields) and its two systems.
- 50%: update the mass or EOL fields of a live connection.
- 20%: collapse a connection (`collapsed = true`), or, in the second run, delete its key.

The script is [`automerge-history-bench.mjs`](automerge-history-bench.mjs), run on a Raspberry Pi 5 with Node 26 and the JS 3.5.0 wasm build. Sizes in KiB:

| Changes | `save()` | Sum of incremental saves | JSON of state | **Snapshot** (new doc from state) | Load `save()` |
|---|---|---|---|---|---|
| 400 | 19.7 | 92.8 | 28.5 | 9.3 | 72 ms |
| 1,000 | 48.8 | 234.1 | 72.6 | 24.0 | 116 ms |
| 2,000 | 93.0 | 459.9 | 133.9 | 43.6 | 130 ms |
| 4,000 | 181.0 | 909.2 | 260.3 | 83.4 | 240 ms |

Delete-instead-of-collapse run, at 4,000 changes: `save()` 172.8, JSON 130.1, snapshot 42.7.

What this shows:
- `save()` grows linearly with the number of changes, at about **45 bytes per change** for this workload. One incremental change is about **230 bytes**, so `save()` is about 5× denser than keeping incrementals. **Compacting incrementals into `save()` regularly is worth doing.**
- `save()` is smaller than the JSON of the state, but about twice the size of a fresh snapshot after 4,000 changes. The ratio keeps growing, because the snapshot tracks live state while `save()` tracks history.
- **Deleting keys does not shrink `save()`** (172.8 against 181.0 KiB). It only halves the live state and the snapshot. Pruning only pays off when a new document is started from the pruned state.
- Rough extrapolation (not measured): a busy chain with about 1,000 edits a day adds about 45 KiB a day, or about 16 MiB a year, in one `save()`. Load time also grows with history. That is manageable, but it is unbounded, so periodic re-basing is a "later" feature, not an M0 blocker.

## 3. Can history be dropped or squashed?

**No, not in 0.12.0.** The primary sources agree:

- automerge#799 (pvh, a maintainer): "Discarding the history is not currently possible without replacing the document: if you don't have the same history, you can't merge the same changes." "Shallow clone" and "cherry pick" (squash) are directions they've discussed, but they are "not yet implemented" and "on the wishlist" with no date. ([#799](https://github.com/automerge/automerge/issues/799))
- automerge#348 "Truncate history" (2022): Orion Henry's interim advice is to "have the nodes coordinate a total document reset every so often - throwing out the old document and starting fresh and/or push highly volatile or ephemeral data out of the primary document". It was closed in August 2026 as "optimistically" resolved by better compression (hexane), not by truncation. ([#348](https://github.com/automerge/automerge/issues/348)) His earlier truncation proposal (a snapshot chunk type, where "Cannot merge past snapshot boundary" is an error for peers with older changes) was never implemented. ([gist](https://gist.github.com/orionz/aaf6a4eedd9974513374fb158663d06b))
- automerge#1231 (December 2025, still open) asks again for truncation, for data retention and load time. ([#1231](https://github.com/automerge/automerge/issues/1231))
- Sedimentree (in the beelay repo) is the authors' design for compressing *ranges* of the commit graph for sync and storage. It keeps the commit graph rather than truncating it, and it is a design document, not a shipped feature of the crate. ([sedimentree.md](https://github.com/automerge/beelay/blob/main/docs/sedimentree.md))

### Starting a fresh document from a snapshot

Mechanically, it's simple. Read the current state (`hydrate(None)`) and write it into an empty document, with `init_from_hydrate` or a transaction. pvh's recipe in #799 does the same thing in JS. In the experiment, the snapshot is the "Snapshot" column above.

**When a peer still on the old document syncs with the new one** (tested in [`automerge-history-merge.mjs`](automerge-history-merge.mjs) against 3.5.0):

1. **Independently created root objects.** Say both documents created `connections` at the root, which is what `from(state)` does. Then the merge has **2 conflicting values for the root key `connections`**, and one whole map wins by op ID ordering, which is arbitrary. A connection added on the fresh document after the reset **vanished from view**, because the stale side's map won. The merged file (2,066 B) was bigger than the old document (1,815 B) and the fresh one (186 B) together, minus a little: **all the old history came back**.
2. **Shared skeleton.** Say the new document is forked from a skeleton both share, so the root objects have the same IDs. Then no map is lost, but every key written on both sides becomes a conflict (2 values for `k1`), and again all the old history comes back (3,096 B against 618 B fresh).

So a reset gains nothing unless old-epoch peers are **refused** at the sync layer. To do that, the new document needs a new identity (for example a document ID or epoch number that the transport checks before it passes on sync messages). A member who was offline across a reset should:
- load the new epoch's snapshot,
- and, at app level, re-apply only the edits it made after the reset point. It can find them with `get_changes(reset_heads)` or a `diff` against the heads the reset was cut at, then replay them as new changes in the new document.

The reset itself needs one peer to decide and announce it, and every peer to pick the same snapshot. Two members resetting at once would create two competing epochs. Because members are equal (handoff §2.3), the rule for choosing must be deterministic, e.g. the lowest snapshot hash wins, or the highest heads.

## 4. Tombstones: deleted map keys and list items

- A delete is not stored as data. It is recorded as a successor on the op it deletes. The deleted op, with its value, stays in the document. ([binary format spec](https://automerge.org/automerge-binary-format-spec/)) Overwritten map values are kept the same way, since every op stays with its successors.
- **Size:** deleted keys and overwritten values stay in `save()` forever (measured above: delete and collapse give about the same `save()` size). In a list or text, deleted elements also stay as invisible list positions, because later inserts may refer to them (this follows from the RGA list design; not measured here). We don't plan any lists that churn, so map keys are what matter here.
- **Sync:** sync exchanges *changes*, not state, so a tombstone costs nothing extra in sync beyond the one delete change that created it. The cost is in `save()` size, load time and memory.
- For us, the choice between `collapsed = true` and deleting the key is a **domain choice, not a storage one**. The glossary already says connections are marked collapsed rather than deleted. Pruning (removing collapsed connections and orphaned systems) only reduces size when it is followed by a re-snapshot into a new epoch.

## 5. Cost of syncing with a peer that's been offline a long time

How the protocol works (`src/sync.rs`, `src/sync/state.rs`, `src/sync/bloom.rs`; based on Kleppmann and Howard, [arXiv:2012.00472](https://arxiv.org/abs/2012.00472)):

- Each side sends its heads, plus a **Bloom filter of every change it has added since the last shared heads** (10 bits per entry and 7 probes, about a 1% false-positive rate, so **about 1.25 bytes per change**). The other side sends every change the filter says is missing, plus everything that depends on those changes. A false positive is caught on the next round through `need`.
- **If the changes to send are more than a third of the whole graph** (`hashes.len() > change_graph.len() / 3`), and the peer supports v2 messages, the sender sends the **whole `save()`** in one message instead. A peer with an empty document always gets the whole `save()`.
- `sync::State::encode()` persists only the shared heads. The docs say to persist it "when you know you will be interacting with the same peer in multiple sessions". Without it, the first Bloom filter covers the **entire history** (about 1.25 B × all changes, in each direction).
- If a peer's `last_sync` names changes this side doesn't have (because state was lost), the protocol sends a reset message and starts again from scratch.

Measured (history of 2,000 to 3,000 changes, with one side offline while the other made N changes):

| Offline changes | With persisted sync state | Without persisted state | Peer with an empty doc |
|---|---|---|---|
| 10 | 3.4 KiB, 4 messages | 8.2 KiB, 4 messages | 97 KiB |
| 100 | 25.3 KiB, 4 messages | 30.1 KiB | 102 KiB |
| 1,000 | 236.5 KiB, 4 messages | 241.4 KiB | 143 KiB (one 139 KiB message) |

- So the cost is about **the uncompressed size of the missing changes** (about 230 B each here). That is roughly what `save_after` returns, and it is *more* than a compressed `save()` once the gap is large. Only when the gap passes a third of the history does the protocol switch to `save()`. (At 1,000 of 3,001 the gap sat just under the threshold. That is why the empty-doc case was cheaper.)
- With a persisted state, the overhead is small (a few hundred bytes of filter and heads). Without one, it adds about 2.5 KiB per 2,000 changes of history, per direction.
- It takes 2 round trips whatever the gap. Over Tor, round-trip latency matters more than bytes for small gaps.
- **A single sync message can be the whole document** (hundreds of KiB now, MiB later). The transport must allow large framed messages. Don't assume a small maximum message size.

## Implications for #8 (M0 document structure)

These are the facts #8 needs. The decisions are #8's to make.

1. **Assume history grows forever inside one document.** Plan the document's identity so it can be re-based later: a map has a stable map ID, plus a document **epoch** (or document ID) that can change. Sync must check the epoch and refuse cross-epoch sync. Otherwise a stale peer brings the old history back and causes conflicts on the root objects.
2. **Keep churn out of the document.** Presence is already planned to stay out (handoff §2.2). Apply the same thinking to anything that updates often and isn't worth merging (e.g. per-tick timers, "last seen" stamps). Every write costs about 45 B forever.
3. **Collapsed versus deleted doesn't change storage cost,** so choose on domain grounds (the glossary already says collapsed). Pruning only shrinks things when it is paired with a new epoch.
4. **Store a `save()` and compact the incrementals often.** It is about 5× smaller than the incrementals and loads faster. samod does this automatically (more than 10 changes).
5. **Persist `sync::State` per peer** (keyed by member), so reconnecting sends a Bloom filter of the gap and not of the whole history.
6. **The re-base procedure needs a deterministic winner** when two members start one concurrently. It also needs an app-level replay of a straggler's post-reset edits (found with `get_changes` / `diff` against the reset heads).
7. **Deterministic connection IDs** (handoff §2.2) also help after a re-base. A replayed edit lands on the same key in the new epoch.
