//! The one error type every command returns (ADR 0008).

use std::fmt;

use polarized_runtime::{
    CreateMapError, EditError, InvalidMapId, InvalidMapName, InvalidSigId, MemberError,
    SettingsError, StoreError, SwitchError,
};
use serde::Serialize;
use specta::Type;

/// Why a command failed: a [`kind`](ErrorKind) the UI can branch on and a
/// message it can show as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CommandError {
    pub kind: ErrorKind,
    pub message: String,
}

/// What sort of failure a [`CommandError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum ErrorKind {
    /// An argument can't be used, such as an over-long map name. Nothing
    /// changed.
    InvalidArgument,
    /// The command names a map this installation isn't in.
    UnknownMap,
    /// The app is shutting down.
    ShutDown,
    /// Something couldn't be written to or read from disk.
    Storage,
    /// The map refused the change.
    Map,
    /// The command names a character that isn't logged in.
    UnknownCharacter,
    /// An EVE SSO login didn't complete. The message says why, such as the
    /// callback port being taken by another program.
    Login,
    /// The OS keychain, where refresh tokens are kept, couldn't be used.
    Keychain,
    /// The user cancelled it, or a newer one replaced it. Nothing to show.
    Cancelled,
    /// The network (Tor, or the map's onion service) isn't ready for this
    /// yet. Trying again later may work.
    Network,
    /// The system clipboard couldn't be used.
    Clipboard,
    /// ESI couldn't be reached for a lookup. Trying again in a moment may
    /// work.
    EsiUnreachable,
    /// The system's default browser couldn't be opened.
    Browser,
    /// The system's dialog for picking a folder couldn't be opened.
    FolderPicker,
}

impl CommandError {
    pub fn new(kind: ErrorKind, message: impl fmt::Display) -> Self {
        Self {
            kind,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<InvalidMapName> for CommandError {
    fn from(e: InvalidMapName) -> Self {
        Self::new(ErrorKind::InvalidArgument, e)
    }
}

impl From<InvalidSigId> for CommandError {
    fn from(e: InvalidSigId) -> Self {
        Self::new(ErrorKind::InvalidArgument, e)
    }
}

impl From<InvalidMapId> for CommandError {
    fn from(e: InvalidMapId) -> Self {
        Self::new(ErrorKind::InvalidArgument, e)
    }
}

impl From<StoreError> for CommandError {
    fn from(e: StoreError) -> Self {
        Self::new(ErrorKind::Storage, e)
    }
}

impl From<CreateMapError> for CommandError {
    fn from(e: CreateMapError) -> Self {
        match e {
            CreateMapError::ShutDown => Self::new(ErrorKind::ShutDown, e),
            CreateMapError::Store(e) => e.into(),
            CreateMapError::TooManyCharacters { .. } => Self::new(ErrorKind::InvalidArgument, e),
        }
    }
}

impl From<SettingsError> for CommandError {
    fn from(e: SettingsError) -> Self {
        match e {
            SettingsError::ShutDown => Self::new(ErrorKind::ShutDown, e),
            SettingsError::Store(e) => e.into(),
        }
    }
}

impl From<polarized_esi::LoginError> for CommandError {
    fn from(e: polarized_esi::LoginError) -> Self {
        match e {
            polarized_esi::LoginError::Keychain(_) => Self::new(ErrorKind::Keychain, e),
            polarized_esi::LoginError::Cancelled => Self::new(ErrorKind::Cancelled, e),
            _ => Self::new(ErrorKind::Login, e),
        }
    }
}

impl From<polarized_esi::KeychainError> for CommandError {
    fn from(e: polarized_esi::KeychainError) -> Self {
        Self::new(ErrorKind::Keychain, e)
    }
}

impl From<SwitchError> for CommandError {
    fn from(e: SwitchError) -> Self {
        match e {
            SwitchError::Unchecked(e) | SwitchError::Member(e) => e.into(),
            SwitchError::GateLoginsUnreadable(_) => Self::new(ErrorKind::Keychain, e),
            SwitchError::Unverifiable => Self::new(ErrorKind::EsiUnreachable, e),
            SwitchError::NotOnAcl
            | SwitchError::NotAllowed
            | SwitchError::NoGateLogin
            | SwitchError::TooManyCharacters { .. } => Self::new(ErrorKind::InvalidArgument, e),
        }
    }
}

impl From<MemberError> for CommandError {
    fn from(e: MemberError) -> Self {
        match e {
            MemberError::Stopped => Self::new(ErrorKind::ShutDown, e),
            MemberError::Store(e) => e.into(),
            // The command named a system, connection or signature the edit
            // can't use.
            MemberError::Edit(
                EditError::UnknownSystem(_)
                | EditError::UnknownConnection(_)
                | EditError::UnknownSignature(_)
                | EditError::SelfConnection(_)
                | EditError::NotAnEnd { .. }
                | EditError::FoundingSide { .. }
                | EditError::AlreadyClaimed { .. }
                | EditError::NotOpen { .. }
                | EditError::NotAClaimant { .. }
                | EditError::Conflicting(_)
                | EditError::Abyssal(_),
            ) => Self::new(ErrorKind::InvalidArgument, e),
            MemberError::Homes(_)
            | MemberError::RenameNotPermitted
            | MemberError::MapDestinations(_) => Self::new(ErrorKind::InvalidArgument, e),
            MemberError::Edit(_) | MemberError::Read(_) => Self::new(ErrorKind::Map, e),
        }
    }
}
