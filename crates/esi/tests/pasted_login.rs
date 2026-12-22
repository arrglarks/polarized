//! A gate login on a box with no browser (the always-on member, ADR 0001):
//! the SSO URL is shown, and the login completes with the redirect
//! reaching the loopback listener (through an SSH tunnel) or with the
//! redirect URL pasted back, whichever comes first.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_esi::{CharacterStatus, Characters, GateVerifier, Keychain, LoginError};
use tokio::sync::mpsc;
use url::Url;

const ARR: u64 = 2112625428;

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    /// No characters yet, and a browser that logs ARR in but never gets
    /// back to the listener: the user has to paste the redirect.
    fn characters_with_no_way_back(&self) -> Characters {
        self.sso.will_log_in(ARR, "Arr Glarks");
        Characters::new(
            self.sso.config(),
            self.keychain.clone(),
            Arc::new(self.sso.browser_that_can_not_load_the_callback()),
            vec![],
        )
    }

    /// The redirect URL the browser couldn't load, once it has one.
    async fn unloaded_callback(&self) -> Url {
        for _ in 0..1000 {
            if let Some(url) = self.sso.unloaded_callbacks().pop() {
                return url;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the browser never got a redirect");
    }
}

#[tokio::test]
async fn a_pasted_redirect_completes_a_gate_login_for_a_new_character() {
    let setup = Setup::new().await;
    let characters = setup.characters_with_no_way_back();
    let (paste, pasted) = mpsc::channel(4);

    let login = characters.add_gate_login(pasted);
    let pasting = async {
        let url = setup.unloaded_callback().await;
        paste.send(format!("  {url}\n")).await.unwrap();
    };
    let (added, ()) = tokio::join!(login, pasting);

    let added = added.unwrap();
    assert_eq!((added.id, added.name.as_str()), (ARR, "Arr Glarks"));
    assert!(setup.keychain.load_gate(ARR).unwrap().is_some());
    assert!(
        setup.keychain.load(ARR).unwrap().is_none(),
        "no tracking login"
    );
    let listed = characters.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, CharacterStatus::Ok);
    // It asked for no scopes, and its tokens pass a peer's gate check.
    let opened = setup.sso.opened_urls().pop().unwrap();
    let query: BTreeMap<_, _> = opened.query_pairs().into_owned().collect();
    assert!(!query.contains_key("scope"), "{opened}");
    assert_eq!(query["code_challenge_method"], "S256");
    let token = characters.gate_token(ARR).await.unwrap();
    let verified = GateVerifier::new(&setup.sso.config())
        .session()
        .check(token.secret())
        .await
        .unwrap();
    assert_eq!(verified.character_id, ARR);
}

#[tokio::test]
async fn the_redirect_reaching_the_listener_completes_it_without_a_paste() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(ARR, "Arr Glarks");
    let characters = Characters::new(
        setup.sso.config(),
        setup.keychain.clone(),
        Arc::new(setup.sso.browser()),
        vec![],
    );
    // Nothing is ever pasted, and stdin may even be closed.
    let (paste, pasted) = mpsc::channel::<String>(1);
    drop(paste);

    let added = characters.add_gate_login(pasted).await.unwrap();

    assert_eq!(added.id, ARR);
    assert!(setup.keychain.load_gate(ARR).unwrap().is_some());
}

#[tokio::test]
async fn a_pasted_redirect_from_another_login_is_refused_and_stores_nothing() {
    let setup = Setup::new().await;
    let characters = setup.characters_with_no_way_back();
    let (paste, pasted) = mpsc::channel(4);

    let login = characters.add_gate_login(pasted);
    let pasting = async {
        let mut url = setup.unloaded_callback().await;
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .into_owned()
            .map(|(k, v)| match k.as_str() {
                "state" => (k, "someone-elses-state".to_owned()),
                _ => (k, v),
            })
            .collect();
        url.query_pairs_mut().clear().extend_pairs(pairs);
        paste.send(url.to_string()).await.unwrap();
    };
    let (refused, ()) = tokio::join!(login, pasting);

    let refused = refused.unwrap_err();
    assert!(
        matches!(refused, LoginError::PastedStateMismatch),
        "{refused:?}"
    );
    assert!(refused.to_string().contains("another login"), "{refused}");
    assert!(setup.keychain.load_gate(ARR).unwrap().is_none());
    assert!(characters.list().is_empty());
}

#[tokio::test]
async fn pasting_something_that_is_not_a_redirect_is_refused() {
    let setup = Setup::new().await;
    let characters = setup.characters_with_no_way_back();
    let (paste, pasted) = mpsc::channel(4);
    paste.send("yes I logged in".to_owned()).await.unwrap();

    let refused = characters.add_gate_login(pasted).await.unwrap_err();

    assert!(matches!(refused, LoginError::NotARedirect), "{refused:?}");
    assert!(characters.list().is_empty());
}

#[tokio::test]
async fn a_pasted_refusal_from_sso_is_reported() {
    let setup = Setup::new().await;
    let characters = setup.characters_with_no_way_back();
    let (paste, pasted) = mpsc::channel(4);

    let login = characters.add_gate_login(pasted);
    let pasting = async {
        let mut url = setup.unloaded_callback().await;
        let state = url
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1
            .into_owned();
        url.query_pairs_mut()
            .clear()
            .append_pair("error", "access_denied")
            .append_pair("state", &state);
        paste.send(url.to_string()).await.unwrap();
    };
    let (refused, ()) = tokio::join!(login, pasting);

    assert!(matches!(refused, Err(LoginError::Denied(_))), "{refused:?}");
}
