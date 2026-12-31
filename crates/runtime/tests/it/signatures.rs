//! Signatures: a probe-scanner paste merged into one system (`apply_scan`),
//! and signatures added, edited and removed by hand.

use polarized_core::{
    EditError, MapName, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, SystemId,
    Timestamp,
};
use polarized_runtime::{Installation, Member, MemberError, Offline};

const A: SystemId = SystemId(31000001);
const B: SystemId = SystemId(31000002);

/// The example paste from #5.
const FULL_SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n\
GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU\n";

async fn member(dir: &std::path::Path) -> (Installation, Member) {
    let installation = Installation::open(dir, Offline).await.unwrap();
    let member = installation
        .create_map(MapName::new("Home".into()).unwrap())
        .await
        .unwrap();
    member.pin_system(A, Timestamp(1)).await.unwrap();
    member.pin_system(B, Timestamp(1)).await.unwrap();
    (installation, member)
}

fn sig(id: &str) -> SigId {
    SigId::parse(id).unwrap()
}

fn ids(list: &[SigId]) -> Vec<&str> {
    list.iter().map(SigId::as_str).collect()
}

async fn signature(member: &Member, system: SystemId, id: &str) -> Option<Signature> {
    let key = SignatureKey {
        system_id: system,
        sig_id: sig(id),
    };
    member.state().await.unwrap().signatures.remove(&key)
}

async fn count(member: &Member, system: SystemId) -> usize {
    let state = member.state().await.unwrap();
    state
        .signatures
        .keys()
        .filter(|k| k.system_id == system)
        .count()
}

#[tokio::test]
async fn a_first_scan_adds_every_signature_in_one_change() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    let mut status = member.status();

    let applied = member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(ids(&applied.added), ["ABC-123", "DEF-456", "GHI-789"]);
    assert!(applied.updated.is_empty());
    assert!(applied.missing.is_empty());
    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one paste, one Changed");
    assert_eq!(
        signature(&member, A, "ABC-123").await,
        Some(Signature {
            system_id: A,
            sig_id: sig("ABC-123"),
            scan_group: ScanGroup::CosmicSignature,
            group: SignatureGroup::Wormhole,
            name: Some("Unstable Wormhole".into()),
            signal_strength: 100.0,
            created_at: Timestamp(10),
            updated_at: Timestamp(10),
            hole_type: None,
            class: None,
            size: None,
            eol: None,
            mass: None,
        })
    );
    assert_eq!(count(&member, B).await, 0, "only the given system");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_smaller_scan_updates_without_blanking_and_only_returns_the_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();

    // ABC-123 rescanned with an empty group; DEF-456 now resolved.
    let smaller = "ABC-123\tCosmic Signature\t\t\t50.0%\t4.2 AU\n\
DEF-456\tCosmic Signature\tRelic Site\tForgotten Frontier\t100.0%\t18 AU";
    let applied = member
        .apply_scan(A, smaller.into(), Timestamp(20))
        .await
        .unwrap()
        .unwrap();

    assert!(applied.added.is_empty());
    assert_eq!(ids(&applied.updated), ["DEF-456"]);
    assert_eq!(ids(&applied.missing), ["GHI-789"]);
    let abc = signature(&member, A, "ABC-123").await.unwrap();
    assert_eq!(abc.group, SignatureGroup::Wormhole, "never blanked");
    assert_eq!(abc.name.as_deref(), Some("Unstable Wormhole"));
    assert_eq!(abc.updated_at, Timestamp(10), "nothing improved");
    let def = signature(&member, A, "DEF-456").await.unwrap();
    assert_eq!(def.group, SignatureGroup::Relic);
    assert_eq!(def.name.as_deref(), Some("Forgotten Frontier"));
    assert_eq!(def.signal_strength, 100.0);
    assert_eq!(def.created_at, Timestamp(10));
    assert_eq!(def.updated_at, Timestamp(20));
    assert!(
        signature(&member, A, "GHI-789").await.is_some(),
        "missing is only returned"
    );
    installation.shutdown().await.unwrap();
}

/// The sidebar doesn't show signal strength, so raising it isn't reported as
/// an update, but it is stored (#728).
#[tokio::test]
async fn a_scan_that_only_raises_a_signal_strength_stores_it_without_reporting_an_update() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();

    let further = FULL_SCAN.replace("12.5%", "40.0%");
    let applied = member
        .apply_scan(A, further, Timestamp(20))
        .await
        .unwrap()
        .unwrap();

    assert!(applied.added.is_empty());
    assert!(applied.updated.is_empty(), "{:?}", applied.updated);
    assert!(applied.missing.is_empty());
    let def = signature(&member, A, "DEF-456").await.unwrap();
    assert_eq!(def.signal_strength, 40.0);
    assert_eq!(def.updated_at, Timestamp(20));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn the_same_scan_again_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();
    let mut status = member.status();

    let applied = member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(20))
        .await
        .unwrap()
        .unwrap();

    assert!(applied.added.is_empty() && applied.updated.is_empty());
    assert!(applied.missing.is_empty());
    assert!(status.try_recv().is_err(), "no change, no Changed");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_scan_with_no_usable_line_is_refused_with_the_reasons() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();

    // A client language the parser doesn't know yet.
    let german = "ABC-123\tKosmische Signatur\tWurmloch\tInstabiles Wurmloch\t100,0%\t4,21 AE";
    let unusable = member
        .apply_scan(A, german.into(), Timestamp(20))
        .await
        .unwrap()
        .unwrap_err();

    assert_eq!(unusable.skipped.len(), 1);
    assert!(
        unusable.to_string().contains("Kosmische Signatur"),
        "{unusable}"
    );
    assert_eq!(count(&member, A).await, 3, "nothing removed or offered");
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_scan_for_a_system_not_on_the_map_is_an_edit_error() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;

    let err = member
        .apply_scan(SystemId(31000099), FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        MemberError::Edit(EditError::UnknownSystem(SystemId(31000099)))
    ));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_signature_edited_by_hand_keeps_its_signal_and_creation_time() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();

    let def_key = SignatureKey {
        system_id: A,
        sig_id: sig("DEF-456"),
    };
    member
        .set_signature_kind(def_key, ScanGroup::CosmicSignature, SignatureGroup::Gas)
        .await
        .unwrap();
    member
        .set_signature_name(def_key, Some("Barren Perimeter Reservoir".into()))
        .await
        .unwrap();
    member
        .add_signature(
            A,
            sig("XYZ-000"),
            ScanGroup::CosmicAnomaly,
            SignatureGroup::Ore,
            None,
            Timestamp(30),
        )
        .await
        .unwrap();

    let def = signature(&member, A, "DEF-456").await.unwrap();
    assert_eq!(def.group, SignatureGroup::Gas);
    assert_eq!(def.name.as_deref(), Some("Barren Perimeter Reservoir"));
    assert_eq!(def.signal_strength, 12.5);
    assert_eq!(def.created_at, Timestamp(10));
    let xyz = signature(&member, A, "XYZ-000").await.unwrap();
    assert_eq!(xyz.scan_group, ScanGroup::CosmicAnomaly);
    assert_eq!(xyz.signal_strength, 0.0);
    assert_eq!(xyz.created_at, Timestamp(30));
    installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn removing_several_signatures_is_one_change_and_skips_unknown_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let (installation, member) = member(tmp.path()).await;
    member
        .apply_scan(A, FULL_SCAN.into(), Timestamp(10))
        .await
        .unwrap()
        .unwrap();
    let mut status = member.status();

    let removed = member
        .remove_signatures(
            A,
            vec![sig("ABC-123"), sig("GHI-789"), sig("NOT-000")],
            Timestamp(20),
        )
        .await
        .unwrap();

    let gone: Vec<String> = removed
        .signatures
        .iter()
        .map(|s| s.sig_id.to_string())
        .collect();
    assert_eq!(gone, ["ABC-123", "GHI-789"]);
    assert!(status.try_recv().is_ok());
    assert!(status.try_recv().is_err(), "one edit, one Changed");
    assert_eq!(count(&member, A).await, 1);
    assert!(signature(&member, A, "DEF-456").await.is_some());
    installation.shutdown().await.unwrap();
}
