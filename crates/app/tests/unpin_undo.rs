//! Unpin's undo (#335, spec #316 §3.1, §15.2): an Unpin that takes the
//! system off the view gets the undo toast, "Unpinned Jita".

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};

use polarized_app::topic::{MapView, Notice, UiMapId, UndoAction};
use polarized_app::{Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const HOME: u32 = 31000709;
const JITA: u32 = 30000142;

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
}

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

/// A map with HOME as its home and JITA pinned, on its own.
async fn map_with_pinned_jita(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), HOME).await.unwrap();
    shell.pin_system(id.clone(), JITA).await.unwrap();
    (shell, id)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn undoables(shell: &Shell<Recorder>) -> Vec<(u32, UndoAction)> {
    shell
        .sink()
        .all::<Notice>()
        .into_iter()
        .filter_map(|n| match n {
            Notice::Undoable { token, action, .. } => Some((token, action)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn an_unpin_that_takes_the_system_off_the_view_gets_an_undo_that_pins_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_pinned_jita(tmp.path()).await;

    shell.unpin_system(id.clone(), JITA).await.unwrap();

    let told = undoables(&shell);
    let [(token, action)] = told.as_slice() else {
        panic!("expected one undoable notice, got {told:?}");
    };
    assert_eq!(
        *action,
        UndoAction::Unpinned {
            system: "Jita".into()
        }
    );
    assert!(view(&shell).await.systems.iter().all(|s| s.id != JITA));

    shell.undo(id.clone(), *token).await.unwrap();

    let v = view(&shell).await;
    let jita = v.systems.iter().find(|s| s.id == JITA).expect("Jita back");
    assert!(jita.pinned);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unpin_that_leaves_the_system_on_the_view_gets_no_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_pinned_jita(tmp.path()).await;
    shell.connect(id.clone(), HOME, JITA).await.unwrap();

    shell.unpin_system(id.clone(), JITA).await.unwrap();

    assert_eq!(undoables(&shell), []);
    shell.shutdown().await;
}

#[tokio::test]
async fn unpinning_the_selected_system_off_the_view_clears_the_selection_and_undo_leaves_it_clear()
{
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_pinned_jita(tmp.path()).await;
    shell.select_system(id.clone(), Some(JITA)).await.unwrap();
    assert_eq!(view(&shell).await.selected, Some(JITA));

    shell.unpin_system(id.clone(), JITA).await.unwrap();
    assert_eq!(view(&shell).await.selected, None);

    let (token, _) = undoables(&shell)[0].clone();
    shell.undo(id.clone(), token).await.unwrap();
    // The panel stays closed until it's opened again (#297).
    assert_eq!(view(&shell).await.selected, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unpin_then_a_newer_undoable_action_refuses_the_unpins_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = map_with_pinned_jita(tmp.path()).await;
    shell.unpin_system(id.clone(), JITA).await.unwrap();
    let (unpin_token, _) = undoables(&shell)[0].clone();
    const AMARR: u32 = 30002187;
    shell.pin_system(id.clone(), AMARR).await.unwrap();
    shell.unpin_system(id.clone(), AMARR).await.unwrap();

    assert!(shell.undo(id.clone(), unpin_token).await.is_err());
    assert!(view(&shell).await.systems.iter().all(|s| s.id != JITA));
    shell.shutdown().await;
}
