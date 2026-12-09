# Concurrent deletes and late writes in the map document's key layout

Research for [#63](https://github.com/arrglarks/polarized/issues/63), part of [#62](https://github.com/arrglarks/polarized/issues/62) (cascade removal).

**Question.** In Automerge 0.12.0 with the flat `<entity>/<field>` layout of `crates/core/src/document.rs`: if member A deletes every key of a system, connection or signature while member B writes one field of it at the same time (or a straggler syncs much later with an older edit), what does the merged document hold? Is the record partial (and so skipped on read) or whole? Can a straggler that never saw the delete bring anything back? What does deleting cost in `save()` size compared with marking collapsed?

**Evidence.** Every claim below is backed by a test in [`crates/core/tests/research_concurrent_deletes.rs`](../../crates/core/tests/research_concurrent_deletes.rs), which runs against the real crate (`polarized-core` with the workspace's pinned `automerge = 0.12.0`, Cargo.lock checksum `2fb84913…`). Run it with:

```sh
cargo test -p polarized-core --test research_concurrent_deletes -- --nocapture
```

`MapDocument` has no delete for systems or connections (ADR 0002), so the test deletes them the way `remove_signature` already deletes signatures: every key with the entity's prefix, directly on the Automerge document. It then loads the bytes back into a `MapDocument`, so every read goes through the crate's real `state()` path.

## Short answers

1. **Delete vs a concurrent write:** the merged document keeps exactly the keys the other member wrote concurrently, and nothing else. Whether the record reads back depends only on whether those keys include every required field:
   - Usually they don't (pin a system, report EOL or mass, mark collapsed, set a wormhole, re-paste a signature with a new strength). The record is **partial and skipped on read**, and its fields stay behind as invisible **orphans**.
   - It comes back **whole** in two cases. First, when the concurrent write covers all the required fields: a connection's only required field is `first_seen`, so a concurrent `set_first_seen` brings the connection back, stripped of its wormholes and reports. Second, when the other member **created the same entity independently** (mapped the same jump, pasted the same signature) without having seen A's copy.
2. **Stragglers:** lateness doesn't matter, only causality does. A straggler that holds the old record but made no edits **brings nothing back**: its changes are already in the deleter's history, and sync skips them. A straggler's edits made before it saw the delete count as concurrent however late they arrive, so they survive as in (1). There is one extra trap. An orphan **re-attaches when the same ID is added again**: `add_connection` writes only `first_seen`, so a later connection between the same two systems inherits the old `collapsed`, `eol` or `mass` report.
3. **Size:** deleting **never shrinks** `save()`. It grows a little, because the deleted ops stay and each gains a successor. Marking collapsed grows it a little more. Only a re-base sheds the bytes.

| Variant (200-system chain; remove 99 connections, 99 systems and their 297 signatures = 2,178 keys) | `save()` bytes | vs baseline |
|---|---:|---:|
| Baseline | 18,885 | |
| Mark the 99 connections collapsed | 19,858 | +973 |
| Delete every key in place, one change | 18,934 | +49 |
| Delete every key in place, one change per entity across 3 actors | 19,132 | +247 |
| Re-base: fresh document holding only what's left | 9,758 | −9,127 |

## Why: how Automerge resolves a map delete

- **A delete only removes the values its author had seen.** For a map key, a local put or delete records as its predecessors (`pred`) exactly the ops visible at that key in the author's document, and marks each of them with the new op as a successor (`succ`). See `local_map_op` in [`rust/automerge/src/transaction/inner.rs` L446–L481 @ 0.12.0](https://github.com/automerge/automerge/blob/37545d0d72b50f52084a2eca2cadf2eb1a5a512a/rust/automerge/src/transaction/inner.rs#L446-L481). `delete` on a map goes through that path with `OpType::Delete` ([same file, L573–L597](https://github.com/automerge/automerge/blob/37545d0d72b50f52084a2eca2cadf2eb1a5a512a/rust/automerge/src/transaction/inner.rs#L573-L597)).
- **An op stays visible unless a non-increment successor covers it.** See `is_visible` in [`rust/automerge/src/op_set2/op_set/visible.rs` L124–L133 @ 0.12.0](https://github.com/automerge/automerge/blob/37545d0d72b50f52084a2eca2cadf2eb1a5a512a/rust/automerge/src/op_set2/op_set/visible.rs#L124-L133). A put that A never saw isn't in A's delete's `pred`, so it has no successor and stays visible after the merge. In effect a map key is a multi-value register in which a concurrent write wins over a delete. Automerge's own [Conflicts page](https://automerge.org/docs/reference/documents/conflicts/) covers only concurrent puts, not put against delete. The source and the tests are the authority here.
- **Our layout makes every field its own register.** `remove_signature` deletes each `<entity>/<field>` key separately ([`document.rs`](../../crates/core/src/document.rs), `remove_signature`). So the rule above applies field by field, and the reader rebuilds a record from whatever keys are left. `read_system`, `read_connection` and `read_signature` return `None` when a required field is missing ([`document.rs`](../../crates/core/src/document.rs)):
  - system: `added_at`
  - connection: `first_seen`
  - signature: `scan_group`, `group`, `signal`, `created_at`, `updated_at`
- **Re-applying known changes is a no-op.** `apply_changes` "is idempotent in the sense that if a change has already been applied it will be ignored", and sync skips hashes the document already has ([`rust/automerge/src/automerge.rs` L1093–L1096, L2023 @ 0.12.0](https://github.com/automerge/automerge/blob/37545d0d72b50f52084a2eca2cadf2eb1a5a512a/rust/automerge/src/automerge.rs#L1093-L1096)). That is why an idle straggler can't resurrect anything.
- **Deletes are stored as successors, never dropped.** The [binary format spec](https://automerge.org/automerge-binary-format-spec/), under "Successors and omitting deletes", says: "Delete operations do not carry any information other than the object ID and key they are deleting. As such they are encoded in the document by appending the operation ID of the delete operation to the successors of the operation creating the data." The deleted op itself stays in the document chunk. So deleting adds a little (successor IDs compress well when they're consecutive, less well when they're spread over many changes and actors) and never removes anything. This matches ADR 0002 and the earlier research in [#15](https://github.com/arrglarks/polarized/issues/15).

## Case by case (test names in brackets)

| A does | B does, concurrently or as a straggler | Merged document | Reads as |
|---|---|---|---|
| `remove_signature` | re-pastes it with a new strength (`upsert_signature` writes only `signal`, `updated_at`) | orphans `signal`, `updated_at` | gone (`signature_removed_while_another_member_updates_it_…`) |
| deletes the system | `set_pinned(true)` | orphan `pinned` | gone. Typed edits then refuse the system (`system_deleted_while_another_member_pins_it_…`) |
| deletes the connection | `report_eol` | orphan `eol` | gone (`connection_deleted_while_another_member_reports_on_it_…`) |
| deletes the connection | `set_first_seen` | `first_seen` only | **whole connection, without wormholes or reports** (`…_rewrites_first_seen_comes_back_whole_but_stripped`) |
| `remove_signature` | pasted the same signature independently, never having seen A's | B's full set of fields | **whole signature** (`an_entity_created_independently_…_comes_back_whole`) |
| deletes | also deletes, or wrote before A's delete and synced | nothing | gone (`deleting_on_both_sides_and_deleting_after_seeing_the_write_…`) |
| deletes the connection, system and signature | an old save that holds them, no edits, synced later | nothing | gone (`an_idle_straggler_with_the_old_record_brings_nothing_back`) |
| deletes, then makes 50 more edits | `mark_collapsed` made offline before the delete, synced afterwards | orphan `collapsed` | gone (`a_straggler_edit_made_offline_before_the_delete_survives_it_however_late_it_syncs`) |
| deletes the connection; B's concurrent `mark_collapsed` leaves an orphan; later anyone calls `add_connection` for the same pair | | `first_seen` (new) + `collapsed` (old) | **new connection that reads as already collapsed** (`an_orphan_field_resurrects_into_the_entity_when_it_is_added_again`) |
| same with a system and an orphaned `pinned`, re-added by `put_system` | | `put_system` rewrites every optional field | clean, unpinned system (same test) |

`upsert_signature` writes every required field on re-add, but it uses `put_opt`/`put_if_changed`, so an orphaned field holding the same value is kept rather than rewritten. That is harmless, because the values match.

## What this means for cascade removal (#62)

These are inputs to the decision, not the decision itself.

- **Delete in place gives no space back.** The `save()` size stays flat or grows. Only a re-base (ADR 0002) sheds bytes: here 52% of the baseline once half the chain is gone.
- **Delete in place is safe against idle stragglers, but not against concurrent edits.** Any member who was offline and edited one of the removed entities leaves invisible orphans. Most stay hidden. Two outcomes are visible:
  - a connection comes back stripped (a concurrent `set_first_seen`, or the same jump mapped again independently);
  - a stale `collapsed`, `eol` or `mass` report re-attaches when the same pair of systems is connected again later.

  The second is a real risk, since wormholes between the same two systems recur. If delete in place is chosen, `add_connection` should write or clear every field on creation, the way `put_system` already does. Otherwise the reader needs some way to tell a field older than the record it belongs to.
- **A per-entity "removed" mark** (one scalar, like `collapsed`) costs about as much as marking collapsed, roughly 10 bytes per entity here. It follows the same last-writer-wins rule, so a concurrent edit doesn't silently undo it. The only thing that could revert it is a concurrent write to the mark itself.
