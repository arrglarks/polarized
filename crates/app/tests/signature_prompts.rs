//! Signature prompts (spec #100 §4.3, §6.5, #109): when the map can't tell
//! which signature a hole is, the installation that jumped or pasted asks,
//! without holding up mapping. A prompt is local to the installation and
//! never written to the map; choosing a candidate claims it, dismissing it
//! claims nothing.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_app::topic::{
    CharacterId, MapView, PromptQuestion, ScanGroup, SignatureGroup, SignaturePrompt, UiMapId,
};
use polarized_app::{Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
/// The home, a C2.
const J123555: u32 = 31000709;
/// A C1.
const J105443: u32 = 31000007;
/// Another C1.
const J222914: u32 = 31000023;

/// Drops every push: these tests read the topics with their getters.
struct Quiet;

impl Sink for Quiet {
    fn emit<E: UiEvent>(&self, _: &E) {}
}

struct Setup {
    sso: FakeSso,
    shell: Shell<Quiet>,
    map: UiMapId,
    start: SystemTime,
}

impl Setup {
    /// A map with home J123555, and Arr logged in, switched on for it and
    /// flying there.
    async fn new(dir: &Path) -> Self {
        let sso = FakeSso::start().await;
        let login = Login {
            config: sso.config(),
            esi: sso.esi_config(),
            keychain: Arc::new(MemoryKeychain::default()),
            browser: Arc::new(sso.browser()),
        };
        let shell = Shell::open(dir, Quiet, login).await.unwrap();
        let map = shell.create_map("Home".into()).await.unwrap();
        shell.add_home(map.clone(), J123555).await.unwrap();
        sso.set_character(ARR, FakeCharacter::in_space(J123555));
        sso.will_log_in(ARR, "Arr Glarks");
        shell.login_character().await.unwrap();
        shell
            .set_character_switch(CharacterId(ARR), map.clone(), true)
            .await
            .unwrap();
        let start = SystemTime::now();
        shell.poll_characters_at(start).await;
        Self {
            sso,
            shell,
            map,
            start,
        }
    }

    /// Arr jumps to `system`, seen `secs` seconds after the start.
    async fn jump(&self, system: u32, secs: u64) {
        self.sso
            .update_character(ARR, |p| p.solar_system_id = system);
        self.shell
            .poll_characters_at(self.start + Duration::from_secs(secs))
            .await;
    }

    /// Adds wormhole signature `sig` in `system` by hand.
    async fn wormhole_sig(&self, system: u32, sig: &str) {
        self.shell
            .set_signature(
                self.map.clone(),
                system,
                sig.into(),
                ScanGroup::Signature,
                SignatureGroup::Wormhole,
                None,
            )
            .await
            .unwrap();
    }

    async fn view(&self) -> MapView {
        self.shell.get_active_map_view().await.unwrap().map.unwrap()
    }

    async fn prompts(&self) -> Vec<SignaturePrompt> {
        self.view().await.prompts
    }
}

fn link(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn a_jump_with_several_candidates_maps_the_plain_connection_and_asks_which_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.wormhole_sig(J123555, "ABC-123").await;
    s.wormhole_sig(J123555, "DEF-456").await;

    s.jump(J105443, 5).await;

    let view = s.view().await;
    assert_eq!(
        view.connections.iter().map(|c| &c.id).collect::<Vec<_>>(),
        vec![&link(J123555, J105443)],
        "the plain connection is mapped at once"
    );
    assert_eq!(
        view.prompts,
        vec![SignaturePrompt {
            question: PromptQuestion::JumpedThrough,
            connection: link(J123555, J105443),
            system_id: J123555,
            far_system_id: J105443,
            far_system_name: "J105443".into(),
            candidates: ids(&["ABC-123", "DEF-456"]),
        }]
    );
    s.shell.shutdown().await;
}

#[tokio::test]
async fn an_open_prompt_does_not_hold_up_mapping() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.wormhole_sig(J123555, "ABC-123").await;
    s.wormhole_sig(J123555, "DEF-456").await;
    s.jump(J105443, 5).await;

    s.jump(J222914, 10).await;

    let view = s.view().await;
    assert_eq!(view.connections.len(), 2);
    assert_eq!(view.prompts.len(), 1, "still asking");
    s.shell.shutdown().await;
}

#[tokio::test]
async fn choosing_a_candidate_claims_it_onto_the_connection_and_the_prompt_goes() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.wormhole_sig(J123555, "ABC-123").await;
    s.wormhole_sig(J123555, "DEF-456").await;
    s.jump(J105443, 5).await;

    s.shell
        .claim_signature(
            s.map.clone(),
            link(J123555, J105443),
            J123555,
            Some("DEF-456".into()),
        )
        .await
        .unwrap();

    let view = s.view().await;
    assert_eq!(view.prompts, vec![]);
    let line = &view.connections[0];
    let home_end = [&line.a_wormhole, &line.b_wormhole]
        .into_iter()
        .find(|w| w.system == J123555)
        .unwrap();
    assert_eq!(home_end.sig_id.as_deref(), Some("DEF-456"));
    s.shell.shutdown().await;
}

#[tokio::test]
async fn dismissing_a_prompt_claims_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.wormhole_sig(J123555, "ABC-123").await;
    s.wormhole_sig(J123555, "DEF-456").await;
    s.jump(J105443, 5).await;

    s.shell
        .dismiss_signature_prompt(s.map.clone(), link(J123555, J105443), J123555)
        .await
        .unwrap();

    let view = s.view().await;
    assert_eq!(view.prompts, vec![]);
    assert_eq!(view.unknowns.len(), 2, "both still unclaimed");
    s.shell.shutdown().await;
}

#[tokio::test]
async fn a_jump_with_one_candidate_resolves_it_without_asking() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.wormhole_sig(J123555, "ABC-123").await;

    s.jump(J105443, 5).await;

    let view = s.view().await;
    assert_eq!(view.unknowns, vec![]);
    assert_eq!(view.prompts, vec![]);
    s.shell.shutdown().await;
}

#[tokio::test]
async fn a_jump_between_connected_systems_asks_for_an_unclaimed_end_even_with_one_candidate() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.shell
        .connect(s.map.clone(), J123555, J105443)
        .await
        .unwrap();
    s.wormhole_sig(J123555, "ABC-123").await;

    s.jump(J105443, 5).await;

    let view = s.view().await;
    assert_eq!(view.connections.len(), 1, "nothing new mapped");
    assert_eq!(
        view.prompts,
        vec![SignaturePrompt {
            question: PromptQuestion::HoleTo,
            connection: link(J123555, J105443),
            system_id: J123555,
            far_system_id: J105443,
            far_system_name: "J105443".into(),
            candidates: ids(&["ABC-123"]),
        }]
    );
    s.shell.shutdown().await;
}

#[tokio::test]
async fn a_jump_between_connected_systems_with_the_end_claimed_asks_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    s.shell
        .connect(s.map.clone(), J123555, J105443)
        .await
        .unwrap();
    s.wormhole_sig(J123555, "ABC-123").await;
    s.wormhole_sig(J123555, "DEF-456").await;
    s.shell
        .claim_signature(
            s.map.clone(),
            link(J123555, J105443),
            J123555,
            Some("ABC-123".into()),
        )
        .await
        .unwrap();

    s.jump(J105443, 5).await;

    assert_eq!(s.prompts().await, vec![]);
    s.shell.shutdown().await;
}

#[tokio::test]
async fn a_paste_asks_for_each_unclaimed_end_with_a_candidate() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    for far in [J105443, J222914] {
        s.shell.connect(s.map.clone(), J123555, far).await.unwrap();
    }

    s.shell
        .paste_scan(
            s.map.clone(),
            Some(J123555),
            "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
             DEF-456\tCosmic Signature\tData Site\tUnsecured Frontier Vault\t100.0%\t8 AU\n"
                .into(),
        )
        .await
        .unwrap();

    let prompts = s.prompts().await;
    let asked: Vec<_> = prompts
        .iter()
        .map(|p| (p.question, p.far_system_id, p.candidates.clone()))
        .collect();
    assert_eq!(
        asked,
        vec![
            (PromptQuestion::HoleTo, J105443, ids(&["ABC-123"])),
            (PromptQuestion::HoleTo, J222914, ids(&["ABC-123"])),
        ]
    );
    s.shell.shutdown().await;
}

#[tokio::test]
async fn a_prompt_goes_when_its_last_candidate_is_claimed_elsewhere() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Setup::new(tmp.path()).await;
    for far in [J105443, J222914] {
        s.shell.connect(s.map.clone(), J123555, far).await.unwrap();
    }
    s.wormhole_sig(J123555, "ABC-123").await;
    s.shell
        .paste_scan(
            s.map.clone(),
            Some(J123555),
            "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n".into(),
        )
        .await
        .unwrap();
    assert_eq!(s.prompts().await.len(), 2);

    s.shell
        .claim_signature(
            s.map.clone(),
            link(J123555, J105443),
            J123555,
            Some("ABC-123".into()),
        )
        .await
        .unwrap();

    assert_eq!(s.prompts().await, vec![], "a claimed sig is never offered");
    s.shell.shutdown().await;
}
