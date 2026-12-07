//! The app's Rust side without Tauri: the installation, the UI model built
//! from it, the commands, and the topic pushes they cause.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use polarized_esi::{Browser, Characters, Keychain, OsKeychain, SsoConfig, SystemBrowser};
use polarized_runtime::{Character, Installation, MapName, OpenError};
use serde::Serialize;

use crate::error::{CommandError, ErrorKind};
use crate::topic::{self, CharacterEntry, CharacterId, MapEntry, MapId, Notice};

/// An event the UI receives: a topic or a [`Notice`].
pub trait UiEvent: tauri_specta::Event + Serialize + Clone + Send + 'static {}

impl<T: tauri_specta::Event + Serialize + Clone + Send + 'static> UiEvent for T {}

/// Where pushes go: the Tauri app handle in the app, a recorder in tests.
pub trait Sink: Send + Sync + 'static {
    fn emit<E: UiEvent>(&self, event: &E);
}

impl<R: tauri::Runtime> Sink for tauri::AppHandle<R> {
    fn emit<E: UiEvent>(&self, event: &E) {
        if let Err(e) = event.emit(self) {
            eprintln!("couldn't push {} to the UI: {e}", E::NAME);
        }
    }
}

/// What logging characters in needs: where EVE SSO is, where refresh tokens
/// go, and which browser to open.
pub struct Login {
    pub config: SsoConfig,
    pub keychain: Arc<dyn Keychain>,
    pub browser: Arc<dyn Browser>,
}

impl Login {
    /// The real EVE SSO (client ID from [`SsoConfig::from_env`]), the OS
    /// keychain and the system browser.
    pub fn system() -> Self {
        Self {
            config: SsoConfig::from_env(),
            keychain: Arc::new(OsKeychain::default()),
            browser: Arc::new(SystemBrowser),
        }
    }
}

/// The open installation plus the UI's view of it.
///
/// Every command takes `&self`, so a `Shell` lives in Tauri's managed state.
pub struct Shell<S> {
    installation: Installation,
    characters: Characters,
    sink: S,
    /// What the topics are built from. Pushes happen while it is locked, so
    /// they reach the sink in the order the model changed.
    model: Mutex<Model>,
    /// Held while the active map is being changed, so the order settings are
    /// written in is the order the model changes in.
    switching: tokio::sync::Mutex<()>,
}

#[derive(Debug, Default)]
struct Model {
    names: BTreeMap<polarized_runtime::MapId, String>,
    active: Option<polarized_runtime::MapId>,
}

impl Model {
    fn installation(&self) -> topic::Installation {
        topic::Installation {
            active_map: self.active.map(MapId::from),
        }
    }

    fn maps(&self) -> topic::Maps {
        let mut maps: Vec<_> = self
            .names
            .iter()
            .map(|(id, name)| MapEntry {
                map_id: (*id).into(),
                name: name.clone(),
                active: self.active == Some(*id),
            })
            .collect();
        maps.sort_by(|a, b| {
            (a.name.to_lowercase(), &a.name, &a.map_id).cmp(&(
                b.name.to_lowercase(),
                &b.name,
                &b.map_id,
            ))
        });
        topic::Maps { maps }
    }

    fn first_map(&self) -> Option<polarized_runtime::MapId> {
        self.maps()
            .maps
            .first()
            .map(|m| m.map_id.as_str().parse().expect("built from a MapId"))
    }
}

impl<S: Sink> Shell<S> {
    /// Opens the installation in `data_dir` and works out the active map: the
    /// one remembered in the settings if it still exists, otherwise the first
    /// in the switcher. Characters are listed as `Ok` until
    /// [`check_characters`](Self::check_characters) runs.
    pub async fn open(
        data_dir: impl Into<PathBuf>,
        sink: S,
        login: Login,
    ) -> Result<Self, OpenError> {
        let installation = Installation::open(data_dir).await?;
        let characters = Characters::new(
            login.config,
            login.keychain,
            login.browser,
            installation
                .characters()
                .into_iter()
                .map(|c| (c.id, c.name)),
        );
        let mut model = Model::default();
        for member in installation.members() {
            match member.state().await {
                Ok(state) => {
                    model
                        .names
                        .insert(member.map_id(), state.meta.name.to_string());
                }
                Err(e) => sink.emit(&Notice::BackgroundFailure {
                    message: format!("map {} can't be read: {e}", member.map_id()),
                }),
            }
        }
        model.active = installation
            .settings()
            .active_map
            .filter(|id| model.names.contains_key(id))
            .or_else(|| model.first_map());
        Ok(Self {
            installation,
            characters,
            sink,
            model: Mutex::new(model),
            switching: tokio::sync::Mutex::new(()),
        })
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// The `installation` topic's current value.
    pub fn get_installation(&self) -> topic::Installation {
        self.model().installation()
    }

    /// The `maps` topic's current value.
    pub fn get_maps(&self) -> topic::Maps {
        self.model().maps()
    }

    /// Every map, as in the `maps` topic.
    pub fn list_maps(&self) -> Vec<MapEntry> {
        self.get_maps().maps
    }

    /// Creates a map named `name` and makes it the active map.
    pub async fn create_map(&self, name: String) -> Result<MapId, CommandError> {
        let name = MapName::new(name)?;
        let _switching = self.switching.lock().await;
        let member = self.installation.create_map(name.clone()).await?;
        let id = member.map_id();
        if let Err(e) = self.remember_active(id).await {
            // The map exists and is shown; only remembering it failed.
            self.sink.emit(&Notice::BackgroundFailure {
                message: format!("the new map couldn't be remembered as active: {e}"),
            });
        }
        let mut model = self.model();
        model.names.insert(id, name.to_string());
        model.active = Some(id);
        self.push_installation(&model);
        self.push_maps(&model);
        Ok(id.into())
    }

    /// Makes `map_id` the active map and remembers it across restarts.
    pub async fn set_active_map(&self, map_id: MapId) -> Result<(), CommandError> {
        let id = self.known_map(&map_id)?;
        let _switching = self.switching.lock().await;
        self.remember_active(id).await?;
        let mut model = self.model();
        if !model.names.contains_key(&id) {
            return Err(unknown_map(&map_id));
        }
        model.active = Some(id);
        self.push_installation(&model);
        self.push_maps(&model);
        Ok(())
    }

    /// Renames the map `map_id`. Any member can rename a map.
    pub async fn rename_map(&self, map_id: MapId, name: String) -> Result<(), CommandError> {
        let id = self.known_map(&map_id)?;
        let name = MapName::new(name)?;
        let member = self
            .installation
            .member(id)
            .ok_or_else(|| unknown_map(&map_id))?;
        member.rename(name.clone()).await?;
        let mut model = self.model();
        model.names.insert(id, name.to_string());
        self.push_maps(&model);
        Ok(())
    }

    /// The `characters` topic's current value.
    pub fn get_characters(&self) -> topic::Characters {
        topic::Characters {
            characters: self
                .characters
                .list()
                .into_iter()
                .map(CharacterEntry::from)
                .collect(),
        }
    }

    /// Logs a character in through EVE SSO in the system browser. Its refresh
    /// token goes in the OS keychain, its ID and name in installation data.
    /// Logging in a character that is already listed renews its login.
    pub async fn login_character(&self) -> Result<CharacterEntry, CommandError> {
        let logged_in = self.characters.login().await?;
        let character = Character {
            id: logged_in.id,
            name: logged_in.name.clone(),
        };
        let saved = self
            .installation
            .update_characters(
                move |list| match list.iter_mut().find(|c| c.id == character.id) {
                    Some(known) => known.name = character.name,
                    None => list.push(character),
                },
            )
            .await;
        if let Err(e) = saved {
            // It isn't listed, so don't keep its token either.
            let _ = self.characters.logout(logged_in.id).await;
            self.push_characters();
            return Err(e.into());
        }
        self.push_characters();
        Ok(logged_in.into())
    }

    /// Logs `character_id` out: removes its refresh token from the OS
    /// keychain and the character from installation data.
    pub async fn logout_character(&self, character_id: CharacterId) -> Result<(), CommandError> {
        let CharacterId(id) = character_id;
        if !self.characters.logout(id).await? {
            return Err(CommandError::new(
                ErrorKind::UnknownCharacter,
                format!("character {id} isn't logged in"),
            ));
        }
        let saved = self
            .installation
            .update_characters(move |list| list.retain(|c| c.id != id))
            .await;
        self.push_characters();
        saved?;
        Ok(())
    }

    /// Checks every character's login with EVE SSO and pushes their statuses.
    /// The app runs this once at start-up.
    pub async fn check_characters(&self) {
        for (id, e) in self.characters.check_all().await {
            self.sink.emit(&Notice::BackgroundFailure {
                message: format!("character {id}: {e}"),
            });
        }
        self.push_characters();
    }

    /// Stops every map, saving each one. Commands fail with
    /// [`ErrorKind::ShutDown`] afterwards.
    pub async fn shutdown(&self) {
        if let Err(e) = self.installation.shutdown().await {
            eprintln!("{e}; their changes are applied again on the next start");
        }
    }

    async fn remember_active(&self, id: polarized_runtime::MapId) -> Result<(), CommandError> {
        self.installation
            .update_settings(move |s| s.active_map = Some(id))
            .await?;
        Ok(())
    }

    fn known_map(&self, map_id: &MapId) -> Result<polarized_runtime::MapId, CommandError> {
        let id = map_id.as_str().parse()?;
        if self.model().names.contains_key(&id) {
            Ok(id)
        } else {
            Err(unknown_map(map_id))
        }
    }

    fn push_installation(&self, model: &Model) {
        self.sink.emit(&model.installation());
    }

    fn push_maps(&self, model: &Model) {
        self.sink.emit(&model.maps());
    }

    fn push_characters(&self) {
        // Read and push under the model lock, so pushes keep their order.
        let _model = self.model();
        self.sink.emit(&self.get_characters());
    }

    fn model(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn unknown_map(map_id: &MapId) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownMap,
        format!("this installation isn't in map {}", map_id.as_str()),
    )
}
