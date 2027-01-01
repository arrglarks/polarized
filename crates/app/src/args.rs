//! Checking command arguments as the UI sends them: plain numbers and
//! text become the domain types the shell works with, or an
//! `InvalidArgument` error.

use std::collections::BTreeSet;

use polarized_releases::Version;
use polarized_runtime::{
    ConnectionId, HoleType, MAX_WARNING_RANGE, OpenPanel, SigId, SignatureKey, SystemId,
    TargetClass,
};
use polarized_sde::Sde;

use crate::error::{CommandError, ErrorKind};
use crate::topic;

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

/// `jumps` as a warning range, if it isn't too wide for one.
pub(crate) fn warning_range(jumps: u32) -> Result<u32, CommandError> {
    if jumps <= MAX_WARNING_RANGE {
        return Ok(jumps);
    }
    Err(CommandError::new(
        ErrorKind::InvalidArgument,
        format!("the warning range is at most {MAX_WARNING_RANGE} jumps, not {jumps}"),
    ))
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

/// `text` as a short class name, such as `C3`, `HS` or `Thera`.
pub(crate) fn target_class(text: &str) -> Result<TargetClass, CommandError> {
    TargetClass::from_short_name(text).ok_or_else(|| {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!("{text:?} is not a class like C3, HS or Thera"),
        )
    })
}

/// `text` without surrounding whitespace, or `None` if that leaves nothing:
/// how edits treat text the user typed.
pub(crate) fn blank_to_none(text: Option<String>) -> Option<String> {
    text.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Parses the sig IDs `ids`, such as `ABC-123`.
pub(crate) fn sig_ids(ids: &[String]) -> Result<BTreeSet<SigId>, CommandError> {
    ids.iter().map(|id| Ok(SigId::parse(id)?)).collect()
}

/// `text` (`"low:high"` or `"low:high@<system>/<sig ID>"`, as the map view
/// sends it) as a connection ID.
pub(crate) fn connection_id(text: &str) -> Result<ConnectionId, CommandError> {
    text.parse()
        .map_err(|e| CommandError::new(ErrorKind::InvalidArgument, e))
}

/// `panel` with its system or connection.
pub(crate) fn open_panel(panel: topic::OpenPanel) -> Result<OpenPanel, CommandError> {
    Ok(match panel {
        topic::OpenPanel::System { system_id } => OpenPanel::System(known_system(system_id)?),
        topic::OpenPanel::Connection { connection_id: id } => {
            OpenPanel::Connection(connection_id(&id)?)
        }
    })
}

/// `text` as a version of Polarized, such as `0.11.0`.
pub(crate) fn version(text: &str) -> Result<Version, CommandError> {
    Version::parse(text).map_err(|e| {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!("{text:?} is not a version: {e}"),
        )
    })
}

/// The key of signature `sig_id` (such as `ABC-123`) in system `system`,
/// which static data must know.
pub(crate) fn signature_key(system: u32, sig_id: &str) -> Result<SignatureKey, CommandError> {
    Ok(SignatureKey {
        system_id: known_system(system)?,
        sig_id: SigId::parse(sig_id.trim())?,
    })
}
