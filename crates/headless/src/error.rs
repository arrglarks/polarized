//! The one error type the subcommands return, in the style of the app's
//! `CommandError` (ADR 0008): a [`kind`](ErrorKind) to branch on and a
//! message to show as is. It crosses the control socket whole, so a
//! subcommand answered by `run` fails the same way as one answered here.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why a subcommand failed: what sort of failure, and the message the
/// command line prints (after `polarized-headless: `).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandError {
    pub kind: ErrorKind,
    pub message: String,
}

/// What sort of failure a [`CommandError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    /// An argument can't be used: an invite that doesn't parse, a
    /// `--character` that doesn't go with the invite, a name several maps
    /// or characters share, or a request this version doesn't understand.
    /// Nothing changed.
    InvalidArgument,
    /// No map has that ID or name here.
    UnknownMap,
    /// No character with that ID or name is logged in here.
    UnknownCharacter,
    /// The character has no gate login on this box.
    NoGateLogin,
    /// The map's ACL doesn't list the character.
    NotAdmitted,
    /// The character isn't in a corporation or alliance the map's access
    /// policy allows.
    NotAllowed,
    /// ESI couldn't be reached to check the character. Trying again later
    /// may work.
    EsiUnreachable,
    /// The map hasn't arrived from a peer yet.
    NotArrived,
    /// The map's onion service didn't come up in time.
    Network,
    /// The map refused the change.
    Map,
    /// Something couldn't be read from or written to disk: the data
    /// directory or the gate login file.
    Storage,
    /// An EVE SSO login didn't complete.
    Login,
    /// Another process has the data directory open and doesn't answer on
    /// its control socket.
    Locked,
    /// The running process couldn't be reached, or its answer read.
    ControlSocket,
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
