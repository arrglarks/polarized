//! [`EsiGate`]'s own tokens, over a fake EVE SSO.

use std::sync::Arc;

use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_esi::{Characters, Poller};
use polarized_gate::EsiGate;
use polarized_runtime::{Character, GateServices, Installation, MemoryNetwork, RecheckTiming};

const ARR: u64 = 2112625428;

/// A gated map's member starts when the installation opens, before its
/// characters can be built from it, so it may ask for a token first.
#[tokio::test]
async fn a_token_asked_for_before_the_characters_are_handed_over_comes_once_they_are() {
    let sso = FakeSso::start().await;
    let keychain = Arc::new(MemoryKeychain::default());
    let browser = Arc::new(sso.browser());
    // ARR's gate login is in the keychain, as a run before left it.
    let earlier = Characters::new(
        sso.config(),
        keychain.clone(),
        browser.clone(),
        [(ARR, "Arr Glarks".to_owned())],
    );
    sso.will_log_in(ARR, "Arr Glarks");
    earlier.gate_login(ARR).await.unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let installation = Installation::open(tmp.path(), MemoryNetwork::new().transport())
        .await
        .unwrap();
    installation
        .update_characters(|list| {
            list.push(Character {
                id: ARR,
                name: "Arr Glarks".into(),
            });
        })
        .await
        .unwrap();
    let poller = Arc::new(Poller::new(sso.esi_config()));
    let (gate, slot) = EsiGate::new(&sso.config(), poller, RecheckTiming::Standard);

    let asked = gate.own_token(ARR);
    let handed_over = async {
        tokio::task::yield_now().await;
        slot.fill(sso.config(), keychain, browser, &installation);
    };
    let (token, ()) = tokio::join!(asked, handed_over);

    assert!(token.is_some(), "no token for ARR");
    installation.shutdown().await.unwrap();
}
