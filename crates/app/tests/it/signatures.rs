//! The selected system, the scanner paste into it, the offer to remove
//! signatures a scan didn't contain, signatures edited by hand (#43), and
//! where each claimed signature's wormhole leads (#88).

use std::path::Path;

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    FarEnd, FarSystem, MapView, Notice, ScanGroup, SignatureGroup, SignatureLine, Size, SystemCard,
    UiMapId,
};
use polarized_app::{ErrorKind, Shell};

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// The example paste from #5.
const FULL_SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n\
GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU\n";

/// ABC-123 seen again without its group, DEF-456 resolved, GHI-789 gone.
const SMALLER_SCAN: &str = "ABC-123\tCosmic Signature\t\t\t50.0%\t4.2 AU\n\
DEF-456\tCosmic Signature\tRelic Site\tForgotten Frontier\t100.0%\t18 AU";

async fn open(dir: &Path) -> Shell<Recorder> {
    Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap()
}

/// A shell with an active map whose homes are J123555 and J105443.
async fn with_map(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    (shell, id)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

async fn card(shell: &Shell<Recorder>, id: u32) -> SystemCard {
    view(shell)
        .await
        .systems
        .into_iter()
        .find(|s| s.id == id)
        .unwrap()
}

fn sig_ids(card: &SystemCard) -> Vec<&str> {
    card.signatures.iter().map(|s| s.sig_id.as_str()).collect()
}

/// The sig IDs `card` offers for removal; none without an offer.
fn offered(card: &SystemCard) -> Vec<String> {
    let offer = card.offered_for_removal.as_ref();
    offer.map(|o| o.sig_ids.clone()).unwrap_or_default()
}

fn notices(shell: &Shell<Recorder>) -> Vec<Notice> {
    shell.sink().all::<Notice>()
}

/// The UI tells a view read before its latest pick from a newer one by this
/// count (#371).
#[tokio::test]
async fn a_view_says_how_many_picks_it_includes() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let before = view(&shell).await.picks;

    let first = shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();
    assert!(first > before, "a view from before the pick looks newer");
    assert_eq!(view(&shell).await.picks, first);

    let second = shell.select_system(id.clone(), None).await.unwrap();
    assert!(second > first);
    assert_eq!(view(&shell).await.picks, second);

    shell
        .select_system(id.clone(), Some(30000142))
        .await
        .unwrap_err();
    assert_eq!(view(&shell).await.picks, second, "a refused pick counted");
}

#[tokio::test]
async fn one_system_is_selected_at_a_time() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    assert_eq!(view(&shell).await.selected, None);

    shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, Some(J123555));
    shell
        .select_system(id.clone(), Some(J105443))
        .await
        .unwrap();
    assert_eq!(view(&shell).await.selected, Some(J105443));
    shell.select_system(id.clone(), None).await.unwrap();
    assert_eq!(view(&shell).await.selected, None);

    let err = shell
        .select_system(id.clone(), Some(30000142))
        .await
        .unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::InvalidArgument,
        "Jita isn't on the map"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn pasting_a_scan_adds_its_signatures_and_names_the_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.sink().clear();

    shell
        .paste_scan(id.clone(), Some(J123555), FULL_SCAN.into())
        .await
        .unwrap();

    assert_eq!(
        notices(&shell),
        [Notice::PasteAccepted {
            map_id: id.clone(),
            system_id: J123555,
            system_name: "J123555".into(),
            added: 3,
            updated: 0,
            missing: vec![],
        }]
    );
    let card = card(&shell, J123555).await;
    assert_eq!(
        card.signatures[0],
        SignatureLine {
            sig_id: "ABC-123".into(),
            scan_group: ScanGroup::Signature,
            group: SignatureGroup::Wormhole,
            name: Some("Unstable Wormhole".into()),
            far_end: None,
            unknown: true,
            can_lead_to: true,
            // Unclaimed and in the Wormhole group: it can expire.
            expires_at: card.signatures[0].expires_at,
            eol_reported: None,
            hole_type: None,
            class: None,
            size: None,
            warning: false,
            conflict: Vec::new(),
        }
    );
    assert!(card.signatures[0].expires_at.is_some());
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789"]);
    assert_eq!(card.offered_for_removal, None);
    assert!(
        self::card(&shell, J105443).await.signatures.is_empty(),
        "only the system pasted into"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_smaller_scan_offers_the_rest_and_removing_takes_exactly_those() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell
        .paste_scan(id.clone(), Some(J123555), FULL_SCAN.into())
        .await
        .unwrap();
    shell.sink().clear();

    shell
        .paste_scan(id.clone(), Some(J123555), SMALLER_SCAN.into())
        .await
        .unwrap();

    assert_eq!(
        notices(&shell),
        [Notice::PasteAccepted {
            map_id: id.clone(),
            system_id: J123555,
            system_name: "J123555".into(),
            added: 0,
            updated: 1,
            missing: vec!["GHI-789".into()],
        }]
    );
    let card = card(&shell, J123555).await;
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789"]);
    assert_eq!(
        card.signatures[0].group,
        SignatureGroup::Wormhole,
        "not blanked"
    );
    assert_eq!(card.signatures[1].group, SignatureGroup::Relic);
    assert_eq!(offered(&card), ["GHI-789"]);

    shell
        .remove_signatures(id.clone(), J123555, offered(&card))
        .await
        .unwrap();

    let card = self::card(&shell, J123555).await;
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456"]);
    assert_eq!(card.offered_for_removal, None, "the offer is gone");
    shell.shutdown().await;
}

/// The sidebar doesn't show signal strength (#728).
#[tokio::test]
async fn the_paste_notice_counts_only_updates_to_a_group_or_name() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let first = "DEF-456\tCosmic Signature\t\t\t12.5%\t18 AU\n\
JKL-012\tCosmic Signature\t\t\t10.0%\t7 AU";
    let only_stronger = "DEF-456\tCosmic Signature\t\t\t40.0%\t18 AU\n\
JKL-012\tCosmic Signature\t\t\t20.0%\t7 AU";
    let one_resolved = "DEF-456\tCosmic Signature\t\t\t60.0%\t18 AU\n\
JKL-012\tCosmic Signature\tGas Site\t\t80.0%\t7 AU";
    shell
        .paste_scan(id.clone(), Some(J123555), first.into())
        .await
        .unwrap();

    for (scan, updated) in [(only_stronger, 0), (one_resolved, 1)] {
        shell.sink().clear();
        shell
            .paste_scan(id.clone(), Some(J123555), scan.into())
            .await
            .unwrap();
        assert_eq!(
            notices(&shell),
            [Notice::PasteAccepted {
                map_id: id.clone(),
                system_id: J123555,
                system_name: "J123555".into(),
                added: 0,
                updated,
                missing: vec![],
            }],
            "{scan}"
        );
    }
    shell.shutdown().await;
}

#[tokio::test]
async fn an_ignored_offer_keeps_the_signatures_until_the_system_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell
        .paste_scan(id.clone(), Some(J123555), FULL_SCAN.into())
        .await
        .unwrap();
    shell
        .paste_scan(id.clone(), Some(J123555), SMALLER_SCAN.into())
        .await
        .unwrap();

    // Changes elsewhere leave the offer alone.
    shell.pin_system(id.clone(), 30000142).await.unwrap();
    shell
        .paste_scan(id.clone(), Some(J105443), FULL_SCAN.into())
        .await
        .unwrap();
    let card = card(&shell, J123555).await;
    assert_eq!(offered(&card), ["GHI-789"]);
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789"]);

    // The next change to the system's signatures withdraws it.
    shell
        .add_signature(
            id.clone(),
            J123555,
            "JKL-012".into(),
            ScanGroup::Signature,
            SignatureGroup::Unknown,
            None,
        )
        .await
        .unwrap();
    let card = self::card(&shell, J123555).await;
    assert_eq!(card.offered_for_removal, None);
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789", "JKL-012"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn dismissing_an_offer_removes_nothing_and_a_later_scan_offers_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    for system in [J123555, J105443] {
        for scan in [FULL_SCAN, SMALLER_SCAN] {
            shell
                .paste_scan(id.clone(), Some(system), scan.into())
                .await
                .unwrap();
        }
    }
    let before = card(&shell, J123555).await;
    let offer = before.offered_for_removal.clone().unwrap();
    shell.sink().clear();

    shell
        .dismiss_removal_offer(id.clone(), J123555, offer.id)
        .await
        .unwrap();

    let after = card(&shell, J123555).await;
    assert_eq!(
        after,
        SystemCard {
            offered_for_removal: None,
            ..before
        },
        "only the offer is gone"
    );
    assert_eq!(notices(&shell), [], "nothing to undo");
    assert_eq!(
        offered(&card(&shell, J105443).await),
        ["GHI-789"],
        "the other system's offer stays"
    );

    shell
        .paste_scan(id.clone(), Some(J123555), SMALLER_SCAN.into())
        .await
        .unwrap();
    assert_eq!(offered(&card(&shell, J123555).await), ["GHI-789"]);
    shell.shutdown().await;
}

/// A popup can time out just as a new scan replaces its offer.
#[tokio::test]
async fn dismissing_an_offer_that_a_newer_scan_replaced_leaves_the_newer_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let mut offers = Vec::new();
    for scan in [FULL_SCAN, SMALLER_SCAN, SMALLER_SCAN] {
        shell
            .paste_scan(id.clone(), Some(J123555), scan.into())
            .await
            .unwrap();
        offers.extend(card(&shell, J123555).await.offered_for_removal);
    }
    let [older, newer] = &offers[..] else {
        panic!("one offer per smaller scan: {offers:?}");
    };

    shell
        .dismiss_removal_offer(id.clone(), J123555, older.id)
        .await
        .unwrap();

    assert_eq!(
        card(&shell, J123555).await.offered_for_removal.as_ref(),
        Some(newer)
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn ordinary_text_is_ignored_silently() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let before = view(&shell).await;
    shell.sink().clear();

    for text in ["hello there", "https://example.com", "", "ABC-123"] {
        shell
            .paste_scan(id.clone(), Some(J123555), text.into())
            .await
            .unwrap();
        shell
            .paste_scan(id.clone(), None, text.into())
            .await
            .unwrap();
    }

    assert!(notices(&shell).is_empty());
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_with_nothing_selected_asks_for_a_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let before = view(&shell).await;
    shell.sink().clear();

    shell
        .paste_scan(id.clone(), None, FULL_SCAN.into())
        .await
        .unwrap();

    assert_eq!(
        notices(&shell),
        [Notice::PasteIgnored {
            reason: "select a system first".into()
        }]
    );
    assert_eq!(view(&shell).await, before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_that_cannot_be_used_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell.sink().clear();

    let german = "ABC-123\tKosmische Signatur\tWurmloch\tInstabiles Wurmloch\t100,0%\t4,21 AE";
    shell
        .paste_scan(id.clone(), Some(J123555), german.into())
        .await
        .unwrap();
    shell
        .paste_scan(id.clone(), Some(30000142), FULL_SCAN.into())
        .await
        .unwrap();

    let reasons: Vec<String> = notices(&shell)
        .into_iter()
        .map(|n| match n {
            Notice::PasteIgnored { reason } => reason,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(reasons.len(), 2);
    assert!(reasons[0].contains("Kosmische Signatur"), "{}", reasons[0]);
    assert!(reasons[1].contains("Jita"), "{}", reasons[1]);
    assert!(card(&shell, J123555).await.signatures.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn signatures_edited_by_hand_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let set = |sig: &str, group, name: Option<&str>| {
        shell.add_signature(
            id.clone(),
            J123555,
            sig.into(),
            ScanGroup::Signature,
            group,
            name.map(String::from),
        )
    };

    set("abc-123", SignatureGroup::Unknown, None).await.unwrap();
    set("DEF-456", SignatureGroup::Data, Some("  "))
        .await
        .unwrap();
    shell
        .set_signature_kind(
            id.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Gas,
        )
        .await
        .unwrap();
    shell
        .set_signature_name(
            id.clone(),
            J123555,
            "ABC-123".into(),
            Some("Bountiful Frontier Reservoir".into()),
        )
        .await
        .unwrap();
    shell
        .remove_signatures(id.clone(), J123555, vec!["DEF-456".into()])
        .await
        .unwrap();
    let err = set("nope", SignatureGroup::Data, None).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);

    let before = card(&shell, J123555).await;
    assert_eq!(
        before.signatures,
        [SignatureLine {
            sig_id: "ABC-123".into(),
            scan_group: ScanGroup::Signature,
            group: SignatureGroup::Gas,
            name: Some("Bountiful Frontier Reservoir".into()),
            far_end: None,
            unknown: false,
            can_lead_to: false,
            expires_at: None,
            eol_reported: None,
            hole_type: None,
            class: None,
            size: None,
            warning: false,
            conflict: Vec::new(),
        }]
    );
    shell.shutdown().await;

    let reopened = open(tmp.path()).await;
    assert_eq!(card(&reopened, J123555).await.signatures, before.signatures);
    reopened.shutdown().await;
}

#[tokio::test]
async fn adding_a_signature_the_system_already_has_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    let add = |sig: &str, group, name: Option<&str>| {
        shell.add_signature(
            id.clone(),
            J123555,
            sig.into(),
            ScanGroup::Signature,
            group,
            name.map(String::from),
        )
    };

    add("ABC-123", SignatureGroup::Data, Some("Ruined Site"))
        .await
        .unwrap();
    let before = card(&shell, J123555).await.signatures;

    let err = add(" abc-123 ", SignatureGroup::Gas, Some("Reservoir"))
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        err.message,
        "J123555 already has ABC-123. Edit it on its row."
    );
    assert_eq!(
        card(&shell, J123555).await.signatures,
        before,
        "kept as it was"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_signatures_kind_and_name_are_each_set_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_map(tmp.path()).await;
    shell
        .add_signature(
            id.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Data,
            Some("Ruined Site".into()),
        )
        .await
        .unwrap();
    let line = |card: SystemCard| {
        let s = &card.signatures[0];
        (s.scan_group, s.group, s.name.clone())
    };

    shell
        .set_signature_kind(
            id.clone(),
            J123555,
            "abc-123".into(),
            ScanGroup::Anomaly,
            SignatureGroup::Combat,
        )
        .await
        .unwrap();
    assert_eq!(
        line(card(&shell, J123555).await),
        (
            ScanGroup::Anomaly,
            SignatureGroup::Combat,
            Some("Ruined Site".into())
        )
    );

    shell
        .set_signature_name(
            id.clone(),
            J123555,
            "ABC-123".into(),
            Some(" Forgotten Frontier ".into()),
        )
        .await
        .unwrap();
    assert_eq!(
        line(card(&shell, J123555).await),
        (
            ScanGroup::Anomaly,
            SignatureGroup::Combat,
            Some("Forgotten Frontier".into())
        )
    );

    shell
        .set_signature_name(id.clone(), J123555, "ABC-123".into(), Some("  ".into()))
        .await
        .unwrap();
    assert_eq!(line(card(&shell, J123555).await).2, None, "blank clears it");

    let err = shell
        .set_signature_kind(
            id.clone(),
            J123555,
            "XYZ-999".into(),
            ScanGroup::Signature,
            SignatureGroup::Gas,
        )
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        sig_ids(&card(&shell, J123555).await),
        ["ABC-123"],
        "nothing added"
    );
    shell.shutdown().await;
}

/// A shell with an active map whose only home is J123555, connected to
/// J105443, with the full scan pasted into J123555.
async fn with_connection(dir: &Path) -> (Shell<Recorder>, UiMapId, String) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.connect(id.clone(), J123555, J105443).await.unwrap();
    shell
        .paste_scan(id.clone(), Some(J123555), FULL_SCAN.into())
        .await
        .unwrap();
    (shell, id, format!("{J105443}:{J123555}"))
}

/// Claims `sig` in `system` for its wormhole of `conn`, seen as `hole_type`.
async fn claim(
    shell: &Shell<Recorder>,
    id: &UiMapId,
    conn: &str,
    system: u32,
    sig: &str,
    hole_type: &str,
) {
    shell
        .claim_signature(id.clone(), conn.into(), system, Some(sig.into()))
        .await
        .unwrap();
    shell
        .set_hole_type(id.clone(), conn.into(), system, Some(hole_type.into()))
        .await
        .unwrap();
}

fn far_end<'a>(card: &'a SystemCard, sig_id: &str) -> Option<&'a FarEnd> {
    card.signatures
        .iter()
        .find(|s| s.sig_id == sig_id)
        .unwrap()
        .far_end
        .as_ref()
}

#[tokio::test]
async fn a_claimed_signature_carries_where_its_wormhole_leads() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, conn) = with_connection(tmp.path()).await;
    claim(&shell, &id, &conn, J123555, "ABC-123", "N062").await;
    shell
        .add_signature(
            id.clone(),
            J105443,
            "XYZ-987".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    claim(&shell, &id, &conn, J105443, "XYZ-987", "K162").await;
    shell
        .set_label(id.clone(), J105443, Some("Farm".into()))
        .await
        .unwrap();

    let home = card(&shell, J123555).await;
    assert_eq!(
        far_end(&home, "ABC-123"),
        Some(&FarEnd {
            connection_id: conn.clone(),
            hole_type: Some("N062".into()),
            size: Some(Size::L),
            system: FarSystem {
                id: J105443,
                name: "J105443".into(),
                class: Some("C1".into()),
                label: Some("Farm".into()),
                home: false,
            },
            collapsed: false,
            far_sig_id: Some("XYZ-987".into()),
            founding: false,
        })
    );
    assert_eq!(far_end(&home, "DEF-456"), None, "unclaimed");
    assert_eq!(far_end(&home, "GHI-789"), None, "an anomaly");
    shell.shutdown().await;
}

#[tokio::test]
async fn the_far_end_shows_a_collapsed_connection_and_a_home() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, conn) = with_connection(tmp.path()).await;
    shell
        .add_signature(
            id.clone(),
            J105443,
            "XYZ-987".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    // Only the far side is known: the home's end has no sig ID or type.
    shell
        .claim_signature(id.clone(), conn.clone(), J105443, Some("XYZ-987".into()))
        .await
        .unwrap();
    shell
        .mark_collapsed(id.clone(), conn.clone())
        .await
        .unwrap();

    let far = card(&shell, J105443).await;
    assert_eq!(
        far_end(&far, "XYZ-987"),
        Some(&FarEnd {
            connection_id: conn.clone(),
            hole_type: None,
            system: FarSystem {
                id: J123555,
                name: "J123555".into(),
                class: Some("C2".into()),
                label: None,
                home: true,
            },
            collapsed: true,
            size: None,
            far_sig_id: None,
            founding: false,
        })
    );
    assert_eq!(
        far_end(&card(&shell, J123555).await, "ABC-123"),
        None,
        "the home's ABC-123 isn't the connection's wormhole"
    );
    shell.shutdown().await;
}
