//! The `characters` topic and the login and logout commands, against a fake
//! EVE SSO and an in-memory keychain.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{self, CharacterEntry, CharacterId, CharacterStatus, LoginPhase};
use polarized_app::{CommandError, ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::Keychain;
use polarized_esi::fake::{FakeSso, MemoryKeychain, PromptingKeychain};

/// Records every push, in order.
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

    fn last<E: UiEvent>(&self) -> Option<E> {
        self.all::<E>().pop()
    }
}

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

    async fn open(&self, dir: &Path) -> Shell<Recorder> {
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: self.keychain.clone(),
            browser: Arc::new(self.sso.browser()),
        };
        Shell::open(dir, Recorder::default(), login).await.unwrap()
    }
}

fn entry(id: u64, name: &str, status: CharacterStatus) -> CharacterEntry {
    CharacterEntry {
        character_id: CharacterId(id),
        name: name.into(),
        status,
        switches: vec![],
        gate_login: false,
    }
}

#[tokio::test]
async fn a_logged_in_character_is_listed_ok_and_still_there_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    assert!(shell.get_characters().characters.is_empty());
    setup.sso.will_log_in(2112625428, "Arr Glarks");

    let logged_in = shell.login_character().await.unwrap();

    let expected = entry(2112625428, "Arr Glarks", CharacterStatus::Ok);
    assert_eq!(logged_in, expected);
    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert_eq!(pushed.characters, vec![expected.clone()]);
    assert_eq!(shell.get_characters(), pushed);
    shell.shutdown().await;
    drop(shell);

    let reopened = setup.open(tmp.path()).await;
    assert_eq!(reopened.get_characters().characters, vec![expected.clone()]);
    reopened.check_characters().await;
    assert_eq!(
        reopened
            .sink()
            .last::<topic::Characters>()
            .unwrap()
            .characters,
        vec![expected]
    );
    reopened.shutdown().await;
}

#[tokio::test]
async fn logging_out_one_of_several_removes_it_and_its_keychain_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    setup.sso.will_log_in(1, "One");
    shell.login_character().await.unwrap();
    setup.sso.will_log_in(2, "Two");
    shell.login_character().await.unwrap();

    shell.logout_character(CharacterId(1)).await.unwrap();

    let remaining = vec![entry(2, "Two", CharacterStatus::Ok)];
    assert_eq!(
        shell.sink().last::<topic::Characters>().unwrap().characters,
        remaining
    );
    assert!(setup.keychain.load(1).unwrap().is_none());
    assert!(setup.keychain.load(2).unwrap().is_some());
    shell.shutdown().await;
    drop(shell);
    let reopened = setup.open(tmp.path()).await;
    assert_eq!(reopened.get_characters().characters, remaining);
    reopened.shutdown().await;
}

#[tokio::test]
async fn logging_out_an_unknown_character_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;

    let err: CommandError = shell.logout_character(CharacterId(9)).await.unwrap_err();

    assert_eq!(err.kind, ErrorKind::UnknownCharacter);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_revoked_token_shows_token_expired_and_logging_in_again_fixes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    setup.sso.will_log_in(7, "Seven");
    shell.login_character().await.unwrap();
    shell.shutdown().await;
    drop(shell);
    setup.sso.revoke(7);

    let shell = setup.open(tmp.path()).await;
    shell.check_characters().await;
    assert_eq!(
        shell.sink().last::<topic::Characters>().unwrap().characters,
        vec![entry(7, "Seven", CharacterStatus::TokenExpired)]
    );

    setup.sso.will_log_in(7, "Seven");
    shell.login_character().await.unwrap();
    assert_eq!(
        shell.sink().last::<topic::Characters>().unwrap().characters,
        vec![entry(7, "Seven", CharacterStatus::Ok)]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn sso_trouble_shows_as_an_esi_error_with_a_retry_time() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    setup.sso.will_log_in(7, "Seven");
    shell.login_character().await.unwrap();
    setup.sso.set_down(true);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open(tmp.path()).await;
    shell.check_characters().await;

    let characters = shell.get_characters().characters;
    assert!(
        matches!(
            characters[..],
            [CharacterEntry {
                status: CharacterStatus::EsiError { .. },
                ..
            }]
        ),
        "{characters:?}"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_failed_login_says_why_and_lists_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let login = Login {
        config: setup.sso.config(),
        esi: setup.sso.esi_config(),
        keychain: setup.keychain.clone(),
        browser: Arc::new(setup.sso.browser_that_declines()),
    };
    let shell = Shell::open(tmp.path(), Recorder::default(), login)
        .await
        .unwrap();

    let err = shell.login_character().await.unwrap_err();

    assert_eq!(err.kind, ErrorKind::Login);
    assert!(err.message.contains("declined"), "{}", err.message);
    assert!(shell.get_characters().characters.is_empty());
    shell.shutdown().await;
}

/// Waits until `done` holds, yielding to other tasks.
async fn until(mut done: impl FnMut() -> bool) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("timed out");
}

#[tokio::test]
async fn a_login_waiting_on_a_keychain_prompt_says_so_and_can_be_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let keychain = Arc::new(PromptingKeychain::default());
    let login = Login {
        config: setup.sso.config(),
        esi: setup.sso.esi_config(),
        keychain: keychain.clone(),
        browser: Arc::new(setup.sso.browser()),
    };
    let shell = Shell::open(tmp.path(), Recorder::default(), login)
        .await
        .unwrap();
    assert_eq!(shell.get_characters().login, None);
    setup.sso.will_log_in(7, "Seven");

    let (result, ()) = tokio::join!(shell.login_character(), async {
        until(|| keychain.waiting() == 1).await;
        until(|| {
            shell.sink().last::<topic::Characters>().map(|t| t.login)
                == Some(Some(LoginPhase::SavingToKeychain))
        })
        .await;
        assert_eq!(
            shell.get_characters().login,
            Some(LoginPhase::SavingToKeychain)
        );
        assert!(shell.cancel_login());
    });

    let err = result.unwrap_err();
    assert_eq!(err.kind, ErrorKind::Cancelled);
    until(|| {
        shell
            .sink()
            .last::<topic::Characters>()
            .unwrap()
            .login
            .is_none()
    })
    .await;
    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert!(pushed.characters.is_empty());
    assert_eq!(shell.get_characters(), pushed);
    keychain.answer();
    until(|| keychain.saves() == 1).await;
    until(|| keychain.load(7).unwrap().is_none()).await;
    shell.shutdown().await;

    // Nothing was listed in installation data either.
    let shell = setup.open(tmp.path()).await;
    assert!(shell.get_characters().characters.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn no_refresh_token_is_written_anywhere_in_the_data_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    shell.create_map("Home".into()).await.unwrap();
    setup.sso.will_log_in(1, "One");
    shell.login_character().await.unwrap();
    setup.sso.will_log_in(2, "Two");
    shell.login_character().await.unwrap();
    shell.check_characters().await;
    shell.shutdown().await;
    drop(shell);

    let issued = setup.sso.refresh_tokens_issued();
    assert!(issued.len() >= 4);
    let mut files = 0;
    for file in walk(tmp.path()) {
        let bytes = std::fs::read(&file).unwrap();
        files += 1;
        for token in &issued {
            assert!(
                !contains(&bytes, token.as_bytes()),
                "{} holds a refresh token",
                file.display()
            );
        }
    }
    assert!(files > 0);
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}
