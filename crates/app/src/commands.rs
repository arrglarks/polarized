//! Tauri commands: thin wrappers over [`Shell`]. Every edit names its
//! `map_id` (ADR 0008).

use tauri::{AppHandle, State};

use polarized_esi::{Browser, SystemBrowser};
use url::Url;

use crate::about::{self, About};
use crate::args;
use crate::error::{CommandError, ErrorKind};
use crate::shell::Shell;
use crate::topic::{
    self, CharacterEntry, CharacterId, ConnectionPick, KillmailId, LeadsTo, MapEntry, Size,
    SystemHit, UiMapId,
};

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
pub async fn set_active_map(shell: AppShell<'_>, map_id: UiMapId) -> Result<(), CommandError> {
    shell.set_active_map(map_id).await
}

/// Creates a map named `name` (1 to 64 UTF-8 bytes) and makes it active.
#[tauri::command]
#[specta::specta]
pub async fn create_map(shell: AppShell<'_>, name: String) -> Result<UiMapId, CommandError> {
    shell.create_map(name).await
}

/// Creates a gated map named `name` whose access policy is `policy` (1 to 16
/// corps and alliances) and makes it active. No character is switched on.
#[tauri::command]
#[specta::specta]
pub async fn create_gated_map(
    shell: AppShell<'_>,
    name: String,
    policy: topic::PolicyIds,
) -> Result<UiMapId, CommandError> {
    shell.create_gated_map(name, policy).await
}

/// The corporations and alliances EVE calls `name` exactly (ignoring case,
/// tickers too). Fails with `InvalidArgument` if none, `EsiUnreachable` if
/// ESI can't be asked.
#[tauri::command]
#[specta::specta]
pub async fn resolve_policy_name(
    shell: AppShell<'_>,
    name: String,
) -> Result<Vec<topic::PolicyEntity>, CommandError> {
    shell.resolve_policy_name(name).await
}

/// The corporations and alliances this installation's characters are in,
/// NPC corporations left out.
#[tauri::command]
#[specta::specta]
pub async fn policy_suggestions(
    shell: AppShell<'_>,
) -> Result<Vec<topic::PolicyEntity>, CommandError> {
    shell.policy_suggestions().await
}

/// What a pasted invite is for, without joining it: the map's name and, if
/// it is gated, its policy and each character checked against it. For a map
/// this installation is in already, only that and the name it has here.
#[tauri::command]
#[specta::specta]
pub async fn preview_invite(
    shell: AppShell<'_>,
    invite: String,
) -> Result<topic::InvitePreview, CommandError> {
    shell.preview_invite(invite).await
}

/// The character EVE calls `name` exactly, with its corporation and
/// whether it is in gated map `map_id`'s access policy: what adding it to
/// the ACL asks to confirm. Fails with `InvalidArgument` if no character
/// has that name, `EsiUnreachable` if ESI can't be asked.
#[tauri::command]
#[specta::specta]
pub async fn resolve_acl_character(
    shell: AppShell<'_>,
    map_id: UiMapId,
    name: String,
) -> Result<topic::CharacterCheck, CommandError> {
    shell.resolve_acl_character(map_id, name).await
}

/// Makes one change to gated map `map_id`'s ACL, as its owner or a
/// manager, and sends the newly signed ACL to every peer (ADR 0018).
#[tauri::command]
#[specta::specta]
pub async fn edit_acl(
    shell: AppShell<'_>,
    map_id: UiMapId,
    edit: topic::UiAclEdit,
) -> Result<topic::AclEditOutcome, CommandError> {
    shell.edit_acl(map_id, edit).await
}

/// Renames the map `map_id` to `name` (1 to 64 UTF-8 bytes). Refused unless
/// this member may (`may_rename` in the `maps` topic).
#[tauri::command]
#[specta::specta]
pub async fn rename_map(
    shell: AppShell<'_>,
    map_id: UiMapId,
    name: String,
) -> Result<(), CommandError> {
    shell.rename_map(map_id, name).await
}

/// Turns the EVE-Scout import on or off for everyone on the map `map_id`
/// (spec #131 §9). Off retires every import on the map at once.
#[tauri::command]
#[specta::specta]
pub async fn set_eve_scout_import(
    shell: AppShell<'_>,
    map_id: UiMapId,
    on: bool,
) -> Result<(), CommandError> {
    shell.set_eve_scout_import(map_id, on).await
}

/// Opens EVE-Scout's website in the system's default browser, never in the
/// app's webview, which ignores `target="_blank"` links (#283).
#[tauri::command]
#[specta::specta]
pub fn open_eve_scout() -> Result<(), CommandError> {
    open_in_browser(&built_in(polarized_eve_scout::WEBSITE), "EVE-Scout")
}

/// Opens zKillboard's website in the system's default browser.
#[tauri::command]
#[specta::specta]
pub fn open_zkillboard() -> Result<(), CommandError> {
    open_in_browser(&built_in(polarized_zkillboard::WEBSITE), "zKillboard")
}

/// Switches this installation's check for new versions on or off (#474).
#[tauri::command]
#[specta::specta]
pub async fn set_update_check(shell: AppShell<'_>, on: bool) -> Result<(), CommandError> {
    shell.set_update_check(on).await
}

/// Chooses what this installation does with zKillboard's kills.
#[tauri::command]
#[specta::specta]
pub async fn set_kills(
    shell: AppShell<'_>,
    choice: topic::KillsChoice,
) -> Result<(), CommandError> {
    shell.set_kills(choice).await
}

/// Chooses the warning range: the most jumps away from a character a kill
/// can be and still give a kill warning, from 0 to 10.
#[tauri::command]
#[specta::specta]
pub async fn set_warning_range(shell: AppShell<'_>, jumps: u32) -> Result<(), CommandError> {
    shell.set_warning_range(jumps).await
}

/// Switches the sound of a kill warning on or off.
#[tauri::command]
#[specta::specta]
pub async fn set_kill_sound(shell: AppShell<'_>, on: bool) -> Result<(), CommandError> {
    shell.set_kill_sound(on).await
}

/// Switches the desktop notification for a kill warning on or off.
#[tauri::command]
#[specta::specta]
pub async fn set_kill_notification(shell: AppShell<'_>, on: bool) -> Result<(), CommandError> {
    shell.set_kill_notification(on).await
}

/// Chooses whether routes are shorter, safer or less secure (#620).
#[tauri::command]
#[specta::specta]
pub async fn set_route_preference(
    shell: AppShell<'_>,
    preference: topic::RoutePreference,
) -> Result<(), CommandError> {
    shell.set_route_preference(preference).await
}

/// Chooses which connections near their end of life routes count on (#621).
#[tauri::command]
#[specta::specta]
pub async fn set_route_eol(shell: AppShell<'_>, eol: topic::RouteEol) -> Result<(), CommandError> {
    shell.set_route_eol(eol).await
}

/// Chooses which connections low on mass routes count on (#621).
#[tauri::command]
#[specta::specta]
pub async fn set_route_mass(
    shell: AppShell<'_>,
    mass: topic::RouteMass,
) -> Result<(), CommandError> {
    shell.set_route_mass(mass).await
}

/// Chooses the smallest hole routes may go through (#621).
#[tauri::command]
#[specta::specta]
pub async fn set_smallest_route_hole(
    shell: AppShell<'_>,
    smallest: topic::SmallestHole,
) -> Result<(), CommandError> {
    shell.set_smallest_route_hole(smallest).await
}

/// Chooses whether jumps are mapped from EVE's logs (#541). On a Mac it asks
/// for the logs folder first if none is chosen. Returns whether the logs are
/// read now: not if the user cancelled that.
#[tauri::command]
#[specta::specta]
pub async fn set_log_reading(shell: AppShell<'_>, on: bool) -> Result<bool, CommandError> {
    shell.set_log_reading(on).await
}

/// Asks the user for EVE's logs folder, in the system's dialog, and reads
/// the logs there, unless reading them is off. Returns whether they chose
/// one: if they cancelled, nothing has changed. A folder without chat logs is
/// refused, with a message saying what to choose.
#[tauri::command]
#[specta::specta]
pub async fn choose_log_folder(shell: AppShell<'_>) -> Result<bool, CommandError> {
    shell.choose_log_folder().await
}

/// Forgets the folder that the user chose, and reads EVE's logs in the
/// default ones again.
#[tauri::command]
#[specta::specta]
pub async fn use_default_log_folders(shell: AppShell<'_>) -> Result<(), CommandError> {
    shell.use_default_log_folders().await
}

/// Takes the notice about EVE's logs away: the hint for a Mac for good, and
/// the one about the chosen folder until that has worked again.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_log_notice(shell: AppShell<'_>) -> Result<(), CommandError> {
    shell.dismiss_log_notice().await
}

/// Never announces `version` of Polarized, or one before it, again.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_new_version(shell: AppShell<'_>, version: String) -> Result<(), CommandError> {
    shell.dismiss_new_version(version).await
}

/// Opens the page of `version`'s release in the system's default browser.
#[tauri::command]
#[specta::specta]
pub fn open_release(version: String) -> Result<(), CommandError> {
    let page = polarized_releases::release_page(&args::version(&version)?);
    open_in_browser(&page, "The release")
}

/// What the About dialog shows: the version, license and notices.
#[tauri::command]
#[specta::specta]
pub fn get_about() -> About {
    About::of_this_build()
}

/// Opens Polarized's repo in the system's default browser.
#[tauri::command]
#[specta::specta]
pub fn open_repository() -> Result<(), CommandError> {
    open_in_browser(&built_in(about::REPOSITORY), "The repository")
}

/// Opens Polarized's issue tracker in the system's default browser.
#[tauri::command]
#[specta::specta]
pub fn open_issue_tracker() -> Result<(), CommandError> {
    open_in_browser(&built_in(about::ISSUES), "The issue tracker")
}

/// One of the app's fixed addresses.
fn built_in(url: &'static str) -> Url {
    Url::parse(url).expect("a valid built-in URL")
}

/// Opens `url`, one of the app's own addresses, in the system's default
/// browser. `name` is what it is, for the error.
fn open_in_browser(url: &Url, name: &str) -> Result<(), CommandError> {
    SystemBrowser.open(url).map_err(|e| {
        CommandError::new(
            ErrorKind::Browser,
            format!("{name} couldn't be opened in your browser: {e}"),
        )
    })
}

/// The `characters` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_characters(shell: AppShell<'_>) -> topic::Characters {
    shell.get_characters()
}

/// The `presence` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_presence(shell: AppShell<'_>) -> topic::Presence {
    shell.get_presence()
}

/// The `kills` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_kills(shell: AppShell<'_>) -> topic::Kills {
    shell.get_kills()
}

/// The `destinations` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_destinations(shell: AppShell<'_>) -> topic::Destinations {
    shell.get_destinations()
}

/// Picks `system`, one of the active map's destinations, whose routes the
/// `destinations` topic then has in full, or none. It is no edit and names
/// no map: another active map ends it.
#[tauri::command]
#[specta::specta]
pub fn pick_destination(shell: AppShell<'_>, system: Option<u32>) -> Result<(), CommandError> {
    shell.pick_destination(system)
}

/// Puts `system` on this installation's own Destinations list, which every
/// map shows and no peer sees. Refused past 100.
#[tauri::command]
#[specta::specta]
pub async fn add_private_destination(shell: AppShell<'_>, system: u32) -> Result<(), CommandError> {
    shell.add_private_destination(system).await
}

/// Takes `system` off this installation's own Destinations list. With
/// `offer_undo`, the removal gets the undo toast if the system's line leaves
/// the list with it.
#[tauri::command]
#[specta::specta]
pub async fn remove_private_destination(
    shell: AppShell<'_>,
    system: u32,
    offer_undo: bool,
) -> Result<(), CommandError> {
    shell.remove_private_destination(system, offer_undo).await
}

/// Makes `system` a destination for every member of the map. Refused to a
/// member that may not edit the homes, for a home, and past 100.
#[tauri::command]
#[specta::specta]
pub async fn add_map_destination(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system: u32,
) -> Result<(), CommandError> {
    shell.add_map_destination(map_id, system).await
}

/// Takes `system` off the map-wide destinations, for every member. With
/// `offer_undo`, the removal gets the undo toast if the system's line leaves
/// the list with it.
#[tauri::command]
#[specta::specta]
pub async fn remove_map_destination(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system: u32,
    offer_undo: bool,
) -> Result<(), CommandError> {
    (shell.remove_map_destination(map_id, system, offer_undo)).await
}

/// Takes away the kill warning about `system`: its notice stays away until
/// the system would alert again (spec #382 §8.5).
#[tauri::command]
#[specta::specta]
pub fn dismiss_kill_warning(shell: AppShell<'_>, system: u32) -> Result<(), CommandError> {
    shell.dismiss_kill_warning(system)
}

/// Opens zKillboard's page of the kill `killmail_id` in the system's default
/// browser. Only for a click, as the request names the kill (spec #382 §7.5).
#[tauri::command]
#[specta::specta]
pub fn open_kill(killmail_id: KillmailId) -> Result<(), CommandError> {
    let page = polarized_zkillboard::kill_page(polarized_runtime::KillmailId(killmail_id.0));
    open_in_browser(&page, "The kill")
}

/// Opens zKillboard's page of the system `system` in the system's default
/// browser. Only for a click, as the request names the system.
#[tauri::command]
#[specta::specta]
pub fn open_system_kills(system: u32) -> Result<(), CommandError> {
    let page = polarized_zkillboard::system_page(args::known_system(system)?);
    open_in_browser(&page, "The system's kills")
}

/// Logs a character in through EVE SSO in the system browser, and returns it
/// once its login is saved to the OS keychain. Fails with `Login` if the user
/// doesn't finish within 5 minutes, declines, or another program holds the
/// callback port, and with `Cancelled` if it is cancelled. The `characters`
/// topic's `login` says how far it has got meanwhile.
#[tauri::command]
#[specta::specta]
pub async fn login_character(shell: AppShell<'_>) -> Result<CharacterEntry, CommandError> {
    shell.login_character().await
}

/// Cancels the login in progress, whether it is waiting for the browser or
/// for the OS keychain. That login fails with `Cancelled` and stores nothing.
/// `false` if no login was running.
#[tauri::command]
#[specta::specta]
pub fn cancel_login(shell: AppShell<'_>) -> bool {
    shell.cancel_login()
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
/// auto-mapped into that map. Switching one on in a second map first needs
/// the user's one-time confirmation: until then nothing changes and the
/// outcome is `NeedsConfirmation`.
#[tauri::command]
#[specta::specta]
pub async fn set_character_switch(
    shell: AppShell<'_>,
    character_id: CharacterId,
    map_id: UiMapId,
    on: bool,
) -> Result<topic::SwitchOutcome, CommandError> {
    shell.set_character_switch(character_id, map_id, on).await
}

/// Sets which parts of a character's presence the other members of a map
/// see: its location, and its ship with or without its name. Its jumps are
/// mapped whatever it hides.
#[tauri::command]
#[specta::specta]
pub async fn set_presence_shown(
    shell: AppShell<'_>,
    character_id: CharacterId,
    map_id: UiMapId,
    shown: topic::PresenceShown,
) -> Result<(), CommandError> {
    shell.set_presence_shown(character_id, map_id, shown).await
}

/// Switches a character off for a gated map though it is the last one on
/// there, after the user said yes to `NeedsLastOffConfirmation`.
#[tauri::command]
#[specta::specta]
pub async fn switch_off_last_character(
    shell: AppShell<'_>,
    character_id: CharacterId,
    map_id: UiMapId,
) -> Result<topic::SwitchOutcome, CommandError> {
    shell.switch_off_last_character(character_id, map_id).await
}

/// Records that the user is fine with characters switched on in more than
/// one map (shared characters). Asked once, after a `NeedsConfirmation`.
#[tauri::command]
#[specta::specta]
pub async fn confirm_shared_characters(shell: AppShell<'_>) -> Result<(), CommandError> {
    shell.confirm_shared_characters().await
}

/// The `active_map_view` topic's current value.
#[tauri::command]
#[specta::specta]
pub async fn get_active_map_view(
    shell: AppShell<'_>,
) -> Result<topic::ActiveMapView, CommandError> {
    shell.get_active_map_view().await
}

/// The web layout's last picture of `map_id`, as `save_web_picture` was given
/// it. `None` if there is none that can be read (#688 D31).
#[tauri::command]
#[specta::specta]
pub async fn get_web_picture(
    shell: AppShell<'_>,
    map_id: UiMapId,
) -> Result<Option<String>, CommandError> {
    shell.get_web_picture(map_id).await
}

/// Keeps `picture` on this computer as `map_id`'s until the map is left. Only
/// the UI knows what is in it.
#[tauri::command]
#[specta::specta]
pub async fn save_web_picture(
    shell: AppShell<'_>,
    map_id: UiMapId,
    picture: String,
) -> Result<(), CommandError> {
    shell.save_web_picture(map_id, picture).await
}

/// Adds `system_id` to the end of the map's home list.
#[tauri::command]
#[specta::specta]
pub async fn add_home(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.add_home(map_id, system_id).await
}

/// Takes `system_id` off the map's home list (not the only home).
#[tauri::command]
#[specta::specta]
pub async fn remove_home(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.remove_home(map_id, system_id).await
}

/// Pins `system_id`, adding it to the map if needed.
#[tauri::command]
#[specta::specta]
pub async fn pin_system(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.pin_system(map_id, system_id).await
}

/// Unpins `system_id`.
#[tauri::command]
#[specta::specta]
pub async fn unpin_system(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.unpin_system(map_id, system_id).await
}

/// Removes `system_id`, which must stand alone (`SystemCard::can_remove`).
#[tauri::command]
#[specta::specta]
pub async fn remove_system(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
) -> Result<(), CommandError> {
    shell.remove_system(map_id, system_id).await
}

/// Sets a system's label, leaving its notes; blank or `null` clears it.
#[tauri::command]
#[specta::specta]
pub async fn set_label(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    label: Option<String>,
) -> Result<(), CommandError> {
    shell.set_label(map_id, system_id, label).await
}

/// Sets a system's notes, leaving its label; blank or `null` clears them.
#[tauri::command]
#[specta::specta]
pub async fn set_notes(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    notes: Option<String>,
) -> Result<(), CommandError> {
    shell.set_notes(map_id, system_id, notes).await
}

/// Connects two systems, adding either to the map if needed.
#[tauri::command]
#[specta::specta]
pub async fn connect(
    shell: AppShell<'_>,
    map_id: UiMapId,
    a: u32,
    b: u32,
) -> Result<(), CommandError> {
    shell.connect(map_id, a, b).await
}

/// Solar systems whose name starts with `query`.
#[tauri::command]
#[specta::specta]
pub fn search_systems(shell: AppShell<'_>, query: String) -> Vec<SystemHit> {
    shell.search_systems(query)
}

/// Solar systems a wormhole signature in `system_id` can lead to: first
/// the neighbours in map `map_id` whose connection's end there is still
/// open (all of them for an empty `query`), then others whose name starts
/// with `query`. Never that system, never an Abyssal one.
#[tauri::command]
#[specta::specta]
pub async fn search_leads_to(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    query: String,
) -> Result<Vec<SystemHit>, CommandError> {
    shell.search_leads_to(map_id, system_id, query).await
}

/// The hole types the hole type field at `end` suggests for `prefix`
/// (#311): case-insensitive prefix matches of the code, the end's possible
/// hole types first (as if no type were entered on it, statics flagged),
/// then every other known type in code order. Nothing for a blank
/// `prefix`.
#[tauri::command]
#[specta::specta]
pub async fn search_hole_types(
    shell: AppShell<'_>,
    map_id: UiMapId,
    end: topic::HoleTypeEnd,
    prefix: String,
) -> Result<Vec<topic::PossibleHoleType>, CommandError> {
    shell.search_hole_types(map_id, end, prefix).await
}

/// Names `target` as the system that wormhole signature `sig_id` in
/// `system_id` leads to ("Leads to"), in one edit: re-points a sig claimed
/// later, then claims it onto the connection to `target` whose end is
/// open, or adds a new hole founded on it, as `pick` says. With several
/// open ends and `Decide`, nothing is written and they come back to pick
/// from. On a founding signature nothing is written yet: the map previews
/// the cascade removal that re-points it, and `confirm_removal` writes it.
#[tauri::command]
#[specta::specta]
pub async fn lead_to(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    target: u32,
    pick: ConnectionPick,
) -> Result<LeadsTo, CommandError> {
    shell.lead_to(map_id, system_id, sig_id, target, pick).await
}

/// "Unknown" on wormhole signature `sig_id`'s row in `system_id`. A
/// founding signature previews the cascade removal from its connection that
/// keeps the signature, written by `confirm_removal`; a sig claimed later is
/// un-claimed at once.
#[tauri::command]
#[specta::specta]
pub async fn lead_to_unknown(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
) -> Result<(), CommandError> {
    shell.lead_to_unknown(map_id, system_id, sig_id).await
}

/// The fix on conflicted signature `sig_id`'s row in `system_id` (spec #100
/// §9.5): keeps connection `keep`'s claim, or none with `null`. Previews a
/// cascade removal when a claimant founded on the signature loses;
/// otherwise un-claims the losers at once.
#[tauri::command]
#[specta::specta]
pub async fn resolve_conflict(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    keep: Option<String>,
) -> Result<(), CommandError> {
    shell
        .resolve_conflict(map_id, system_id, sig_id, keep)
        .await
}

/// Selects `system_id` in the map, or clears the selection with `null`.
/// Returns the `picks` of the first view that includes it.
#[tauri::command]
#[specta::specta]
pub async fn select_system(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: Option<u32>,
) -> Result<u32, CommandError> {
    shell.select_system(map_id, system_id).await
}

/// Handles text pasted with Ctrl+V while `system_id` (or nothing) is
/// selected. Only probe-scanner pastes do anything; the outcome is a notice.
#[tauri::command]
#[specta::specta]
pub async fn paste_scan(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: Option<u32>,
    text: String,
) -> Result<(), CommandError> {
    shell.paste_scan(map_id, system_id, text).await
}

/// Adds a new signature by hand ("Add signature"). A blank name is none.
/// An ID the system already has is refused with a message to show.
#[tauri::command]
#[specta::specta]
pub async fn add_signature(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    scan_group: topic::ScanGroup,
    group: topic::SignatureGroup,
    name: Option<String>,
) -> Result<(), CommandError> {
    shell
        .add_signature(map_id, system_id, sig_id, scan_group, group, name)
        .await
}

/// Sets the kind of an existing signature, its scan group and group
/// together, and nothing else of it.
#[tauri::command]
#[specta::specta]
pub async fn set_signature_kind(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    scan_group: topic::ScanGroup,
    group: topic::SignatureGroup,
) -> Result<(), CommandError> {
    shell
        .set_signature_kind(map_id, system_id, sig_id, scan_group, group)
        .await
}

/// Sets the name of an existing signature, and nothing else of it. Blank
/// or `null` clears it.
#[tauri::command]
#[specta::specta]
pub async fn set_signature_name(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    name: Option<String>,
) -> Result<(), CommandError> {
    shell
        .set_signature_name(map_id, system_id, sig_id, name)
        .await
}

/// Remove in a paste's offer to remove these missing signatures from a
/// system. If any is claimed, it previews the cascade removal of what they
/// take together, shown in the view's `removal` until `confirm_removal` or
/// `cancel_removal`. If none is, they are removed at once.
#[tauri::command]
#[specta::specta]
pub async fn remove_signatures(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_ids: Vec<String>,
) -> Result<(), CommandError> {
    shell.remove_signatures(map_id, system_id, sig_ids).await
}

/// Previews a paste's Remove of these missing signatures: all of them, or
/// only those that take no systems, as `scope` says. Nothing is written.
#[tauri::command]
#[specta::specta]
pub async fn preview_missing_removal(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_ids: Vec<String>,
    scope: topic::PasteScope,
) -> Result<(), CommandError> {
    shell
        .preview_missing_removal(map_id, system_id, sig_ids, scope)
        .await
}

/// Sets the hole type of the wormhole in `system_id` at one end of
/// `connection` (its ID, as in `ConnectionLine::id`), leaving its sig
/// alone. Blank clears it.
#[tauri::command]
#[specta::specta]
pub async fn set_hole_type(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    system_id: u32,
    hole_type: Option<String>,
) -> Result<(), CommandError> {
    shell
        .set_hole_type(map_id, connection, system_id, hole_type)
        .await
}

/// Sets the size of `connection`'s wormhole pair (its ID, as in
/// `ConnectionLine::id`) by hand. `null` clears it. It counts only while
/// the hole types give no size.
#[tauri::command]
#[specta::specta]
pub async fn set_connection_size(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    size: Option<Size>,
) -> Result<(), CommandError> {
    shell.set_connection_size(map_id, connection, size).await
}

/// Claims wormhole signature `sig_id` in `system_id` for `connection` (its
/// ID, as in `ConnectionLine::id`), carrying over what was seen on it.
/// `null` or blank un-claims the sig claimed at that end.
/// On a founding signature's side it switches that signature: another
/// connection takes `connection`'s place, whose ID is returned. Un-claiming
/// can also make the view show `connection` as one with another (ADR 0010),
/// whose ID is then returned. `null` when `connection` keeps its ID.
#[tauri::command]
#[specta::specta]
pub async fn claim_signature(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    system_id: u32,
    sig_id: Option<String>,
) -> Result<Option<String>, CommandError> {
    shell
        .claim_signature(map_id, connection, system_id, sig_id)
        .await
}

/// Dismisses the signature prompt about `connection`'s end in `system_id`,
/// claiming nothing.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_signature_prompt(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    system_id: u32,
) -> Result<(), CommandError> {
    shell
        .dismiss_signature_prompt(map_id, connection, system_id)
        .await
}

/// Dismisses the offer to remove the signatures a scan of `system_id`
/// didn't contain, removing none. `offer` is its ID: dismissing one that a
/// newer scan has replaced does nothing.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_removal_offer(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    offer: u32,
) -> Result<(), CommandError> {
    shell.dismiss_removal_offer(map_id, system_id, offer).await
}

/// Records that a connection was seen at end-of-life `stage` just now.
#[tauri::command]
#[specta::specta]
pub async fn report_eol(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    stage: topic::EolStage,
) -> Result<(), CommandError> {
    shell.report_eol(map_id, connection, stage).await
}

/// Clears a connection's EOL report, whoever made it (#113).
#[tauri::command]
#[specta::specta]
pub async fn clear_eol(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
) -> Result<(), CommandError> {
    shell.clear_eol(map_id, connection).await
}

/// Records that a connection's mass was seen reduced or critical just now.
#[tauri::command]
#[specta::specta]
pub async fn report_mass(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    mass: topic::MassState,
) -> Result<(), CommandError> {
    shell.report_mass(map_id, connection, mass).await
}

/// Clears a connection's mass report, whoever made it (#587).
#[tauri::command]
#[specta::specta]
pub async fn clear_mass(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
) -> Result<(), CommandError> {
    shell.clear_mass(map_id, connection).await
}

/// Sets the hole type seen on an unknown system's wormhole signature
/// (`sig_id` in `system_id`). Blank clears it; it must be a real type.
#[tauri::command]
#[specta::specta]
pub async fn set_signature_hole(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    hole_type: Option<String>,
) -> Result<(), CommandError> {
    shell
        .set_signature_hole(map_id, system_id, sig_id, hole_type)
        .await
}

/// Sets the class an unknown system's wormhole (signature `sig_id` in
/// `system_id`) leads into, by hand, such as `C3` or `HS`. Blank or `null`
/// clears it.
#[tauri::command]
#[specta::specta]
pub async fn set_signature_class(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    target_class: Option<String>,
) -> Result<(), CommandError> {
    shell
        .set_signature_class(map_id, system_id, sig_id, target_class)
        .await
}

/// Sets the size of an unknown system's wormhole (signature `sig_id` in
/// `system_id`) by hand. `null` clears it. It counts only while the hole
/// type gives no size.
#[tauri::command]
#[specta::specta]
pub async fn set_signature_size(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    size: Option<Size>,
) -> Result<(), CommandError> {
    shell
        .set_signature_size(map_id, system_id, sig_id, size)
        .await
}

/// Records that an unknown system's wormhole (signature `sig_id` in
/// `system_id`) was seen at end-of-life `stage` just now.
#[tauri::command]
#[specta::specta]
pub async fn report_signature_eol(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    stage: topic::EolStage,
) -> Result<(), CommandError> {
    shell
        .report_signature_eol(map_id, system_id, sig_id, stage)
        .await
}

/// Clears the EOL report on an unknown system's wormhole (signature
/// `sig_id` in `system_id`), whoever made it (#113).
#[tauri::command]
#[specta::specta]
pub async fn clear_signature_eol(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
) -> Result<(), CommandError> {
    shell.clear_signature_eol(map_id, system_id, sig_id).await
}

/// Records that an unknown system's wormhole (signature `sig_id` in
/// `system_id`) was seen with its mass reduced or critical just now.
#[tauri::command]
#[specta::specta]
pub async fn report_signature_mass(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
    mass: topic::MassState,
) -> Result<(), CommandError> {
    shell
        .report_signature_mass(map_id, system_id, sig_id, mass)
        .await
}

/// Clears the mass report on an unknown system's wormhole (signature
/// `sig_id` in `system_id`), whoever made it (#587).
#[tauri::command]
#[specta::specta]
pub async fn clear_signature_mass(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
) -> Result<(), CommandError> {
    shell.clear_signature_mass(map_id, system_id, sig_id).await
}

/// Marks a connection collapsed. It stays on the map with no estimate.
#[tauri::command]
#[specta::specta]
pub async fn mark_collapsed(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
) -> Result<(), CommandError> {
    shell.mark_collapsed(map_id, connection).await
}

/// Previews removing a connection (its ID, as in `ConnectionLine::id`) by
/// hand: the view's `removal` shows what it takes. `keep` is the end to keep
/// when neither end reaches a home. Nothing is written until
/// `confirm_removal`.
#[tauri::command]
#[specta::specta]
pub async fn preview_connection_removal(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    keep: Option<u32>,
) -> Result<(), CommandError> {
    shell
        .preview_connection_removal(map_id, connection, keep)
        .await
}

/// The × on signature `sig_id`'s row in `system`. A claimed signature
/// previews the cascade removal from the connection that claims it, shown
/// in the view's `removal` until `confirm_removal` or `cancel_removal`. An
/// unclaimed one is removed at once.
#[tauri::command]
#[specta::specta]
pub async fn remove_signature(
    shell: AppShell<'_>,
    map_id: UiMapId,
    system_id: u32,
    sig_id: String,
) -> Result<(), CommandError> {
    shell.remove_signature(map_id, system_id, sig_id).await
}

/// Drops the map's removal preview, writing nothing.
#[tauri::command]
#[specta::specta]
pub async fn cancel_removal(shell: AppShell<'_>, map_id: UiMapId) -> Result<(), CommandError> {
    shell.cancel_removal(map_id).await
}

/// Confirms the map's previewed removal with the alternative `choice`
/// names, in one commit. Refused, writing nothing, if the map no longer
/// offers that alternative.
#[tauri::command]
#[specta::specta]
pub async fn confirm_removal(
    shell: AppShell<'_>,
    map_id: UiMapId,
    choice: topic::RemovalChoice,
) -> Result<(), CommandError> {
    shell.confirm_removal(map_id, choice).await
}

/// Says that this installation has tidied up the web of `map_id`, which gets
/// the undo toast. The UI keeps the picture from before it, and shows that
/// again once `undo` succeeds.
#[tauri::command]
#[specta::specta]
pub fn tidied_up(shell: AppShell<'_>, map_id: UiMapId) -> Result<(), CommandError> {
    shell.tidied_up(map_id)
}

/// Undoes the action whose `Undoable` notice carried `map_id` and `token`,
/// in one commit. Refused once the token has stopped working: after its
/// toast closed, a newer undoable action, a switch of the active map, or a
/// new epoch.
#[tauri::command]
#[specta::specta]
pub async fn undo(shell: AppShell<'_>, map_id: UiMapId, token: u32) -> Result<(), CommandError> {
    shell.undo(map_id, token).await
}

/// The undo toast for `map_id` and `token` closed without Undo: the token
/// stops working.
#[tauri::command]
#[specta::specta]
pub async fn forget_undo(
    shell: AppShell<'_>,
    map_id: UiMapId,
    token: u32,
) -> Result<(), CommandError> {
    shell.forget_undo(map_id, token).await
}

/// Overrides when a connection was first seen.
#[tauri::command]
#[specta::specta]
pub async fn set_first_seen(
    shell: AppShell<'_>,
    map_id: UiMapId,
    connection: String,
    at: topic::UtcMillis,
) -> Result<(), CommandError> {
    shell.set_first_seen(map_id, connection, at).await
}

/// The `active_map_peers` topic's current value.
#[tauri::command]
#[specta::specta]
pub fn get_active_map_peers(shell: AppShell<'_>) -> topic::ActiveMapPeers {
    shell.get_active_map_peers()
}

/// Puts an invite to `map_id` on the clipboard. Fails with `Network` if the
/// map's onion service doesn't come up in time, and with `Map` while a
/// joined map hasn't arrived.
#[tauri::command]
#[specta::specta]
pub async fn copy_invite(shell: AppShell<'_>, map_id: UiMapId) -> Result<(), CommandError> {
    shell.copy_invite(map_id).await
}

/// Joins the map an invite (as pasted) is for and makes it active. Fails
/// with `InvalidArgument`, saying why, if the invite can't be used. For a map
/// this installation is in already, adds the invite's addresses to its known
/// peers instead.
#[tauri::command]
#[specta::specta]
pub async fn join_map(shell: AppShell<'_>, invite: String) -> Result<UiMapId, CommandError> {
    shell.join_map(invite).await
}

/// Leaves `map_id` and deletes it here; another map becomes active. The UI
/// asks the user first. The owner of a gated map is asked again (see
/// [`topic::LeaveOutcome`]).
#[tauri::command]
#[specta::specta]
pub async fn leave_map(
    shell: AppShell<'_>,
    map_id: UiMapId,
) -> Result<topic::LeaveOutcome, CommandError> {
    shell.leave_map(map_id).await
}

/// Leaves `map_id` though this member owns it, once the user has said yes
/// to [`topic::LeaveOutcome::NeedsOwnerConfirmation`].
#[tauri::command]
#[specta::specta]
pub async fn leave_map_anyway(
    shell: AppShell<'_>,
    map_id: UiMapId,
) -> Result<topic::LeaveOutcome, CommandError> {
    shell.leave_map_anyway(map_id).await
}

/// Makes the member with signing key `key` (from the `active_map_peers`
/// topic's `ownership`) a manager of the gated map `map_id`, as its owner.
#[tauri::command]
#[specta::specta]
pub async fn add_manager(
    shell: AppShell<'_>,
    map_id: UiMapId,
    key: String,
) -> Result<(), CommandError> {
    shell.add_manager(map_id, key).await
}

/// Takes the manager with signing key `key` off the gated map `map_id`'s
/// managers, as its owner.
#[tauri::command]
#[specta::specta]
pub async fn remove_manager(
    shell: AppShell<'_>,
    map_id: UiMapId,
    key: String,
) -> Result<(), CommandError> {
    shell.remove_manager(map_id, key).await
}

/// Hands ownership of the gated map `map_id` over to the manager with
/// signing key `key`. The UI asks the user first.
#[tauri::command]
#[specta::specta]
pub async fn hand_over_ownership(
    shell: AppShell<'_>,
    map_id: UiMapId,
    key: String,
) -> Result<(), CommandError> {
    shell.hand_over_ownership(map_id, key).await
}

/// Doesn't make the previous owner of the gated map `map_id` a manager,
/// as its new owner.
#[tauri::command]
#[specta::specta]
pub async fn decline_previous_owner(
    shell: AppShell<'_>,
    map_id: UiMapId,
) -> Result<(), CommandError> {
    shell.decline_previous_owner(map_id).await
}
