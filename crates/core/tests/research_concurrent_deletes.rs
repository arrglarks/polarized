//! Research for issue #63 (child of #62): what happens in the map document's
//! flat `<entity>/<field>` key layout when one member deletes every key of an
//! entity while another member, or a straggler, writes some of them.
//!
//! Findings: `docs/research/concurrent-deletes.md`. These tests are throwaway
//! research on a never-merged branch; run with
//! `cargo test -p polarized-core --test research_concurrent_deletes -- --nocapture`.
//!
//! `MapDocument` has no delete for systems or connections (ADR 0002), so
//! `delete_entity` does it the way `remove_signature` does, directly on the
//! Automerge document behind a saved `MapDocument`, then loads it back so every
//! read below goes through the crate's real read path.

use automerge::transaction::Transactable;
use automerge::{AutoCommit, ROOT, ReadDoc};
use polarized_core::{
    ActorId, ConnectionId, HoleType, MapDocument, MapId, MapName, MassState, PeerSyncState,
    ScanGroup, SigId, Signature, SignatureGroup, System, SystemId, Timestamp, Wormhole,
};

const MAP: MapId = MapId([7; 16]);
const HOME: SystemId = SystemId(31000005);
const OUT: SystemId = SystemId(30000142);
/// Length of the `PZMD` header `MapDocument::save` puts in front of Automerge's bytes.
const HEADER: usize = 41;
/// A plausible "now", so timestamps encode at realistic size.
const NOW: i64 = 1_765_000_000_000;

fn t(offset: i64) -> Timestamp {
    Timestamp::from_unix_millis(NOW + offset)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn sig(system: SystemId, id: &str, group: SignatureGroup, at: i64) -> Signature {
    Signature {
        system_id: system,
        sig_id: SigId::parse(id).unwrap(),
        scan_group: ScanGroup::CosmicSignature,
        group,
        name: None,
        signal_strength: 100.0,
        created_at: t(at),
        updated_at: t(at),
    }
}

fn wormhole(sig_id: &str, hole: &str) -> Wormhole {
    Wormhole {
        sig_id: Some(SigId::parse(sig_id).unwrap()),
        hole_type: Some(HoleType::parse(hole).unwrap()),
    }
}

/// Exchanges sync messages both ways until neither side has anything to send.
fn sync(a: &mut MapDocument, b: &mut MapDocument) {
    let (mut a_to_b, mut b_to_a) = (PeerSyncState::new(), PeerSyncState::new());
    for _ in 0..100 {
        let from_a = a.generate_sync_message(&mut a_to_b);
        if let Some(msg) = &from_a {
            b.receive_sync_message(&mut b_to_a, msg).unwrap();
        }
        let from_b = b.generate_sync_message(&mut b_to_a);
        if let Some(msg) = &from_b {
            a.receive_sync_message(&mut a_to_b, msg).unwrap();
        }
        if from_a.is_none() && from_b.is_none() {
            return;
        }
    }
    panic!("sync did not settle");
}

/// The Automerge document inside a `MapDocument`, with all its history.
fn automerge_of(doc: &mut MapDocument, actor: &ActorId) -> (Vec<u8>, AutoCommit) {
    let bytes = doc.save();
    let (header, body) = bytes.split_at(HEADER);
    let am = AutoCommit::load(body)
        .unwrap()
        .with_actor(automerge::ActorId::from(actor.0.clone()));
    (header.to_vec(), am)
}

/// Deletes every `<entity>/<field>` key of `entity` in `collection`, as the
/// member `by`, exactly as `remove_signature` does for signatures.
fn delete_entity(doc: &mut MapDocument, by: &ActorId, collection: &str, entity: &str) {
    let (header, mut am) = automerge_of(doc, by);
    let (_, obj) = am.get(ROOT, collection).unwrap().unwrap();
    let prefix = format!("{entity}/");
    let keys: Vec<String> = am
        .map_range(&obj, prefix.clone()..)
        .map(|item| item.key.into_owned())
        .take_while(|k| k.starts_with(&prefix))
        .collect();
    assert!(!keys.is_empty(), "nothing to delete for {entity}");
    for k in keys {
        am.delete(&obj, k.as_str()).unwrap();
    }
    let mut bytes = header;
    bytes.extend(am.save());
    *doc = MapDocument::load(doc.id(), by.clone(), &bytes).unwrap();
}

/// The raw field names left in `collection` for `entity`, whatever the reader
/// makes of them.
fn raw_fields(doc: &mut MapDocument, collection: &str, entity: &str) -> Vec<String> {
    let me = doc.actor_id();
    let (_, am) = automerge_of(doc, &me);
    let (_, obj) = am.get(ROOT, collection).unwrap().unwrap();
    let prefix = format!("{entity}/");
    am.map_range(&obj, prefix.clone()..)
        .map(|item| item.key.into_owned())
        .take_while(|k| k.starts_with(&prefix))
        .map(|k| k[prefix.len()..].to_owned())
        .collect()
}

/// Creator A with HOME and OUT connected, wormhole and reports set, a
/// signature on each side; B a member who has synced all of it.
fn two_members() -> (MapDocument, MapDocument, ConnectionId) {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(0))).unwrap();
    a.put_system(&System::new(OUT, t(0))).unwrap();
    let id = a.add_connection(HOME, OUT, t(10)).unwrap();
    a.set_wormhole(id, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    a.set_wormhole(id, OUT, &wormhole("XYZ-999", "K162"))
        .unwrap();
    a.report_mass(id, MassState::Reduced, t(20)).unwrap();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5))
        .unwrap();
    a.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 6))
        .unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    (a, b, id)
}

// ----- Q1: delete vs a concurrent write to one field -----

#[test]
fn signature_removed_while_another_member_updates_it_comes_back_partial_and_is_skipped() {
    let (mut a, mut b, _) = two_members();
    let key = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5).key();

    assert!(a.remove_signature(&key).unwrap());
    // B re-pastes the same signature with a new strength: upsert writes only
    // the fields that changed (signal, updated_at).
    let mut updated = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5);
    updated.signal_strength = 42.0;
    updated.updated_at = t(500);
    b.upsert_signature(&updated).unwrap();
    sync(&mut a, &mut b);

    for doc in [&mut a, &mut b] {
        assert!(!doc.state().unwrap().signatures.contains_key(&key));
        // The concurrently written fields survive the delete as orphans.
        assert_eq!(
            raw_fields(doc, "signatures", "31000005:ABC-123"),
            ["signal", "updated_at"]
        );
    }
}

#[test]
fn system_deleted_while_another_member_pins_it_comes_back_partial_and_is_skipped() {
    let (mut a, mut b, _) = two_members();
    delete_entity(&mut a, &actor(1), "systems", &HOME.to_string());
    b.set_pinned(HOME, true).unwrap();
    sync(&mut a, &mut b);

    for doc in [&mut a, &mut b] {
        assert!(!doc.state().unwrap().systems.contains_key(&HOME));
        assert_eq!(raw_fields(doc, "systems", &HOME.to_string()), ["pinned"]);
    }
    // Edits through the typed API now refuse the system: the orphan is
    // invisible to everything but a raw scan.
    assert!(b.set_pinned(HOME, false).is_err());
}

#[test]
fn connection_deleted_while_another_member_reports_on_it_comes_back_partial_and_is_skipped() {
    let (mut a, mut b, id) = two_members();
    delete_entity(&mut a, &actor(1), "connections", &id.to_string());
    b.report_eol(id, t(600)).unwrap();
    sync(&mut a, &mut b);

    for doc in [&mut a, &mut b] {
        assert!(!doc.state().unwrap().connections.contains_key(&id));
        assert_eq!(raw_fields(doc, "connections", &id.to_string()), ["eol"]);
    }
}

#[test]
fn connection_deleted_while_another_member_rewrites_first_seen_comes_back_whole_but_stripped() {
    // first_seen is a connection's only required field, so a concurrent write
    // to it alone is enough for the record to read back.
    let (mut a, mut b, id) = two_members();
    delete_entity(&mut a, &actor(1), "connections", &id.to_string());
    b.set_first_seen(id, t(5)).unwrap();
    sync(&mut a, &mut b);

    for doc in [&mut a, &mut b] {
        let state = doc.state().unwrap();
        let c = &state.connections[&id];
        assert_eq!(c.first_seen, t(5));
        assert_eq!(c.low_wormhole, Wormhole::default());
        assert_eq!(c.high_wormhole, Wormhole::default());
        assert_eq!(c.mass, None);
    }
}

#[test]
fn an_entity_created_independently_and_concurrently_with_its_delete_comes_back_whole() {
    // B never saw the signature, pastes it itself (every field written) while
    // A removes A's copy: A's delete only covers A's own ops.
    let (mut a, mut b, _) = two_members();
    let s = sig(HOME, "NEW-001", SignatureGroup::Data, 50);
    a.upsert_signature(&s).unwrap();
    b.upsert_signature(&s).unwrap();
    assert!(a.remove_signature(&s.key()).unwrap());
    sync(&mut a, &mut b);

    for doc in [&mut a, &mut b] {
        assert_eq!(doc.state().unwrap().signatures[&s.key()], s);
    }
}

#[test]
fn deleting_on_both_sides_and_deleting_after_seeing_the_write_leave_nothing() {
    let (mut a, mut b, _) = two_members();
    let key = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5).key();
    a.remove_signature(&key).unwrap();
    b.remove_signature(&key).unwrap();
    sync(&mut a, &mut b);
    assert!(raw_fields(&mut a, "signatures", "31000005:ABC-123").is_empty());

    // And a delete issued after the write has synced covers it: only
    // causally concurrent writes survive.
    let (mut a, mut b, _) = two_members();
    let mut updated = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5);
    updated.signal_strength = 42.0;
    b.upsert_signature(&updated).unwrap();
    sync(&mut a, &mut b);
    a.remove_signature(&key).unwrap();
    sync(&mut a, &mut b);
    assert!(raw_fields(&mut b, "signatures", "31000005:ABC-123").is_empty());
}

// ----- Q2: stragglers -----

#[test]
fn an_idle_straggler_with_the_old_record_brings_nothing_back() {
    let (mut a, b, id) = two_members();
    // C is an old save of B's copy: it holds the whole record but never
    // edited it.
    let mut b = b;
    let old = b.save();
    delete_entity(&mut a, &actor(1), "connections", &id.to_string());
    delete_entity(&mut a, &actor(1), "systems", &OUT.to_string());
    a.remove_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 6).key())
        .unwrap();
    // Much later the straggler syncs. Its changes are already in A's history
    // (same hashes), so there is nothing new to apply.
    let mut c = MapDocument::load(a.id(), actor(3), &old).unwrap();
    assert!(c.state().unwrap().connections.contains_key(&id));
    sync(&mut a, &mut c);
    for doc in [&mut a, &mut c] {
        let state = doc.state().unwrap();
        assert!(!state.connections.contains_key(&id));
        assert!(!state.systems.contains_key(&OUT));
        assert_eq!(state.signatures.len(), 1);
        assert!(raw_fields(doc, "connections", &id.to_string()).is_empty());
    }
}

#[test]
fn a_straggler_edit_made_offline_before_the_delete_survives_it_however_late_it_syncs() {
    let (mut a, b, id) = two_members();
    let mut c = b;
    // C edits offline. Then A deletes, many unrelated edits pass, and only
    // then does C sync: lateness doesn't matter, causality does.
    c.mark_collapsed(id, t(700)).unwrap();
    delete_entity(&mut a, &actor(1), "connections", &id.to_string());
    for i in 0..50 {
        a.upsert_signature(&sig(HOME, &format!("AAA-{i:03}"), SignatureGroup::Gas, i))
            .unwrap();
    }
    sync(&mut a, &mut c);
    for doc in [&mut a, &mut c] {
        assert!(!doc.state().unwrap().connections.contains_key(&id));
        assert_eq!(
            raw_fields(doc, "connections", &id.to_string()),
            ["collapsed"]
        );
    }
}

#[test]
fn an_orphan_field_resurrects_into_the_entity_when_it_is_added_again() {
    // The orphan left by a concurrent write is invisible until someone adds
    // the same entity again. add_connection writes only first_seen, so the
    // old collapse mark joins the new connection.
    let (mut a, mut b, id) = two_members();
    delete_entity(&mut a, &actor(1), "connections", &id.to_string());
    b.mark_collapsed(id, t(700)).unwrap();
    sync(&mut a, &mut b);
    assert!(!a.state().unwrap().connections.contains_key(&id));

    a.add_connection(HOME, OUT, t(9_000)).unwrap();
    let state = a.state().unwrap();
    let c = &state.connections[&id];
    assert_eq!(c.first_seen, t(9_000));
    assert_eq!(c.collapsed.as_ref().map(|r| r.at), Some(t(700)));

    // put_system, by contrast, writes every optional field, so a re-added
    // system scrubs an orphaned pin; upsert_signature rewrites every
    // required field and clears a stale name.
    let (mut a, mut b, _) = two_members();
    delete_entity(&mut a, &actor(1), "systems", &HOME.to_string());
    b.set_pinned(HOME, true).unwrap();
    sync(&mut a, &mut b);
    a.put_system(&System::new(HOME, t(9_000))).unwrap();
    assert!(!a.state().unwrap().systems[&HOME].pinned);
}

// ----- Q3: save() size: delete vs mark collapsed vs re-base -----

const SYSTEMS: u32 = 200;
/// The cascade removes connections `CUT..` and the systems past `CUT`.
const CUT: u32 = 100;

fn system(i: u32) -> SystemId {
    SystemId(31_000_000 + i)
}

fn sig_name(i: u32, n: u32) -> String {
    let letter = |k: u32| char::from(b'A' + (k % 26) as u8);
    format!("{}{}{}-{:03}", letter(i / 26), letter(i), letter(n), i)
}

/// A chain of `systems` systems, each with three signatures, each link a
/// connection with both wormholes and a mass report.
fn build(systems: u32) -> (MapDocument, Vec<ConnectionId>) {
    let mut doc = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    let mut connections = Vec::new();
    for i in 0..systems {
        let at = i64::from(i) * 60_000;
        doc.put_system(&System::new(system(i), t(at))).unwrap();
        for n in 0..3 {
            let group = if n == 0 {
                SignatureGroup::Wormhole
            } else {
                SignatureGroup::Relic
            };
            doc.upsert_signature(&sig(system(i), &sig_name(i, n), group, at))
                .unwrap();
        }
        if i > 0 {
            let id = doc.add_connection(system(i - 1), system(i), t(at)).unwrap();
            doc.set_wormhole(id, system(i - 1), &wormhole(&sig_name(i - 1, 0), "H296"))
                .unwrap();
            doc.set_wormhole(id, system(i), &wormhole(&sig_name(i, 0), "K162"))
                .unwrap();
            doc.report_mass(id, MassState::Reduced, t(at + 1)).unwrap();
            connections.push(id);
        }
    }
    (doc, connections)
}

#[test]
fn save_size_delete_vs_mark_collapsed_vs_rebase() {
    let (mut baseline, connections) = build(SYSTEMS);
    let base = baseline.save().len();
    let cut = &connections[CUT as usize..];

    // Mark collapsed: one report per connection.
    let (mut collapsed, _) = build(SYSTEMS);
    for id in cut {
        collapsed.mark_collapsed(*id, t(10_000_000)).unwrap();
    }
    let collapsed = collapsed.save().len();

    // Delete in place: every key of the cut connections, of the systems past
    // CUT, and of their signatures. Once as one big change, once as one change
    // per entity spread over three members (closer to removals by hand).
    let (deleted_keys, deleted) = delete_cut(cut, false);
    let (_, deleted_spread) = delete_cut(cut, true);

    // Re-base: a fresh document holding only what's left.
    let (mut rebased, _) = build(CUT + 1);
    let rebased = rebased.save().len();

    println!("keys deleted: {deleted_keys}");
    println!("baseline        {base:>7} bytes");
    println!(
        "mark collapsed  {collapsed:>7} bytes ({:+})",
        collapsed as i64 - base as i64
    );
    println!(
        "delete in place {deleted:>7} bytes ({:+})",
        deleted as i64 - base as i64
    );
    println!(
        "delete, spread  {deleted_spread:>7} bytes ({:+})",
        deleted_spread as i64 - base as i64
    );
    println!(
        "re-base         {rebased:>7} bytes ({:+})",
        rebased as i64 - base as i64
    );

    // Deleting never shrinks the save: the deleted ops stay, gaining a
    // successor each.
    assert!(deleted >= base);
    assert!(deleted_spread >= base);
    assert!(rebased < base / 2 + base / 10);
}

/// Builds the full chain, deletes the cut in place and returns how many keys
/// went and the size of `save()` afterwards.
fn delete_cut(cut: &[ConnectionId], change_per_entity: bool) -> (usize, usize) {
    let (mut doc, _) = build(SYSTEMS);
    let (header, mut am) = automerge_of(&mut doc, &actor(1));
    let mut doomed: Vec<(&str, String)> = Vec::new();
    doomed.extend(cut.iter().map(|c| ("connections", format!("{c}/"))));
    doomed.extend((CUT + 1..SYSTEMS).map(|i| ("systems", format!("{}/", system(i)))));
    doomed.extend((CUT + 1..SYSTEMS).map(|i| ("signatures", format!("{}:", system(i)))));
    let mut deleted_keys = 0;
    for (n, (collection, prefix)) in doomed.iter().enumerate() {
        if change_per_entity {
            am.set_actor(automerge::ActorId::from(actor(1 + (n % 3) as u8).0));
        }
        let (_, obj) = am.get(ROOT, *collection).unwrap().unwrap();
        let keys: Vec<String> = am
            .map_range(&obj, prefix.clone()..)
            .map(|item| item.key.into_owned())
            .take_while(|k| k.starts_with(prefix.as_str()))
            .collect();
        for k in &keys {
            am.delete(&obj, k.as_str()).unwrap();
        }
        deleted_keys += keys.len();
        if change_per_entity {
            am.commit();
        }
    }
    let mut bytes = header;
    bytes.extend(am.save());
    let mut doc = MapDocument::load(doc.id(), actor(1), &bytes).unwrap();
    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), CUT as usize);
    assert_eq!(state.systems.len(), CUT as usize + 1);
    assert_eq!(state.signatures.len(), 3 * (CUT as usize + 1));
    (deleted_keys, doc.save().len())
}
