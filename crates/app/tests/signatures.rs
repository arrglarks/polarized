//! The selected system, the scanner paste into it, the offer to remove
//! signatures a scan didn't contain, and signatures edited by hand (#43).

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{
    MapView, Notice, ScanGroup, SignatureGroup, SignatureLine, SystemCard, UiMapId,
};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

/// The example paste from #5.
const FULL_SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n\
GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU\n";

/// ABC-123 seen again without its group, DEF-456 resolved, GHI-789 gone.
const SMALLER_SCAN: &str = "ABC-123\tCosmic Signature\t\t\t50.0%\t4.2 AU\n\
DEF-456\tCosmic Signature\tRelic Site\tForgotten Frontier\t100.0%\t18 AU";

#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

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

fn notices(shell: &Shell<Recorder>) -> Vec<Notice> {
    shell.sink().all::<Notice>()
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
            signal: 100.0,
        }
    );
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789"]);
    assert!(card.offered_for_removal.is_empty());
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
    assert_eq!(card.offered_for_removal, ["GHI-789"]);

    shell
        .remove_signatures(id.clone(), J123555, card.offered_for_removal.clone())
        .await
        .unwrap();

    let card = self::card(&shell, J123555).await;
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456"]);
    assert!(card.offered_for_removal.is_empty(), "the offer is gone");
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
    assert_eq!(card.offered_for_removal, ["GHI-789"]);
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789"]);

    // The next change to the system's signatures withdraws it.
    shell
        .set_signature(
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
    assert!(card.offered_for_removal.is_empty());
    assert_eq!(sig_ids(&card), ["ABC-123", "DEF-456", "GHI-789", "JKL-012"]);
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
        shell.set_signature(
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
    set(
        "ABC-123",
        SignatureGroup::Gas,
        Some("Bountiful Frontier Reservoir"),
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
            signal: 0.0,
        }]
    );
    shell.shutdown().await;

    let reopened = open(tmp.path()).await;
    assert_eq!(card(&reopened, J123555).await.signatures, before.signatures);
    reopened.shutdown().await;
}
