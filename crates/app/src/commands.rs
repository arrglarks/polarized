//! Tauri commands: thin wrappers over [`Shell`]. Every edit names its
//! `map_id` (ADR 0008).

use tauri::{AppHandle, State};

use crate::error::CommandError;
use crate::shell::Shell;
use crate::topic::{self, CharacterEntry, CharacterId, MapEntry, MapId, SystemHit};

type AppShell<'a> = State<'a, Shell<AppHandle>>;

/// The `installation` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_installation(shell: AppShell<'_>) -> topic::Installation {
    shell.get_installation()
}

/// The `maps` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_maps(shell: AppShell<'_>) -> topic::Maps {
    shell.get_maps()
}

/// Every map, as in the `maps` topic.
#[tauri::command]
#[specta::specta]
pub fn list_maps(shell: AppShell<'_>) -> Vec<MapEntry> {
    shell.list_maps()
}

/// Makes `map_id` the active map.
#[tauri::command]
#[specta::specta]
pub async fn set_active_map(shell: AppShell<'_>, map_id: MapId) -> Result<(), CommandError> {
    shell.set_active_map(map_id).await
}

/// Creates a map named `name` (1 to 64 UTF-8 bytes) and makes it active.
#[tauri::command]
#[specta::specta]
pub async fn create_map(shell: AppShell<'_>, name: String) -> Result<MapId, CommandError> {
    shell.create_map(name).await
}

/// Renames the map `map_id` to `name` (1 to 64 UTF-8 bytes).
#[tauri::command]
#[specta::specta]
pub async fn rename_map(
    shell: AppShell<'_>,
    map_id: MapId,
    name: String,
) -> Result<(), CommandError> {
    shell.rename_map(map_id, name).await
}

/// The `characters` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_characters(shell: AppShell<'_>) -> topic::Characters {
    shell.get_characters()
}

/// Logs a character in through EVE SSO in the system browser, and returns it
/// once the browser comes back. Fails with `Login` if the user doesn't finish
/// within 5 minutes, declines, or another program holds the callback port.
#[tauri::command]
#[specta::specta]
pub async fn login_character(shell: AppShell<'_>) -> Result<CharacterEntry, CommandError> {
    shell.login_character().await
}

/// Logs a character out and removes its login from the OS keychain.
#[tauri::command]
#[specta::specta]
pub async fn logout_character(
    shell: AppShell<'_>,
    character_id: CharacterId,
) -> Result<(), CommandError> {
    shell.logout_character(character_id).await
}

/// Switches a character on or off for a map. While on, its jumps are
/// auto-mapped into that map.
#[tauri::command]
#[specta::specta]
pub async fn set_character_switch(
    shell: AppShell<'_>,
    character_id: CharacterId,
    map_id: MapId,
    on: bool,
) -> Result<(), CommandError> {
    shell.set_character_switch(character_id, map_id, on).await
}

/// The `active_map_view` topic's current value.
#[tauri::command]
#[specta::specta]
pub async fn get_active_map_view(
    shell: AppShell<'_>,
) -> Result<topic::ActiveMapView, CommandError> {
    shell.get_active_map_view().await
}

/// Adds `system_id` to the end of the map's home list.
#[tauri::command]
#[specta::specta]
pub async fn add_home(
    shell: AppShell<'_>,
    map_id: MapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.add_home(map_id, system_id).await
}

/// Takes `system_id` off the map's home list (not the only home).
#[tauri::command]
#[specta::specta]
pub async fn remove_home(
    shell: AppShell<'_>,
    map_id: MapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.remove_home(map_id, system_id).await
}

/// Pins `system_id`, adding it to the map if needed.
#[tauri::command]
#[specta::specta]
pub async fn pin_system(
    shell: AppShell<'_>,
    map_id: MapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.pin_system(map_id, system_id).await
}

/// Unpins `system_id`.
#[tauri::command]
#[specta::specta]
pub async fn unpin_system(
    shell: AppShell<'_>,
    map_id: MapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.unpin_system(map_id, system_id).await
}

/// Sets a system's label and notes; blank or `null` clears them.
#[tauri::command]
#[specta::specta]
pub async fn edit_system(
    shell: AppShell<'_>,
    map_id: MapId,
    system_id: u32,
    label: Option<String>,
    notes: Option<String>,
) -> Result<(), CommandError> {
    shell.edit_system(map_id, system_id, label, notes).await
}

/// Connects two systems, adding either to the map if needed.
#[tauri::command]
#[specta::specta]
pub async fn add_connection(
    shell: AppShell<'_>,
    map_id: MapId,
    a: u32,
    b: u32,
) -> Result<(), CommandError> {
    shell.add_connection(map_id, a, b).await
}

/// Solar systems whose name starts with `query`.
#[tauri::command]
#[specta::specta]
pub fn search_systems(shell: AppShell<'_>, query: String) -> Vec<SystemHit> {
    shell.search_systems(query)
}
