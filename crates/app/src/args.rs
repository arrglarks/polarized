//! Checking command arguments as the UI sends them: plain numbers and
//! text become the domain types the shell works with, or an
//! `InvalidArgument` error.

use polarized_runtime::{ConnectionId, HoleType, SystemId};
use polarized_sde::Sde;

use crate::error::{CommandError, ErrorKind};

/// `id` as a system ID, if static data knows the system.
pub(crate) fn known_system(id: u32) -> Result<SystemId, CommandError> {
    let id = SystemId(id);
    match Sde::embedded().system(id) {
        Some(_) => Ok(id),
        None => Err(CommandError::new(
            ErrorKind::InvalidArgument,
            format!("there is no solar system with ID {id}"),
        )),
    }
}

/// `text` as a hole type static data knows, such as `H296` or `K162`.
pub(crate) fn known_hole_type(text: &str) -> Result<HoleType, CommandError> {
    let invalid = |e: &dyn std::fmt::Display| CommandError::new(ErrorKind::InvalidArgument, e);
    let hole_type = HoleType::parse(text).map_err(|e| invalid(&e))?;
    match Sde::embedded().hole_type(&hole_type) {
        Some(_) => Ok(hole_type),
        None => Err(invalid(&format!("there is no wormhole type {hole_type}"))),
    }
}

/// `text` without surrounding whitespace, or `None` if that leaves nothing:
/// how edits treat text the user typed.
pub(crate) fn blank_to_none(text: Option<String>) -> Option<String> {
    text.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// `text` (`"low:high"`) as a connection ID.
pub(crate) fn connection_id(text: &str) -> Result<ConnectionId, CommandError> {
    text.parse()
        .map_err(|e| CommandError::new(ErrorKind::InvalidArgument, e))
}
