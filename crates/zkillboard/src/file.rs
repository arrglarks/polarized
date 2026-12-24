//! One of the feed's files, reduced to what Polarized uses of it. Pilots,
//! corporations and alliances are in the file too: they are never parsed,
//! so they can't be kept or logged.

use std::time::SystemTime;

use polarized_core::{Kill, KillmailId, SystemId, Timestamp};
use serde::Deserialize;
use serde_json::Value;

/// What the file under a number says.
#[derive(Debug)]
pub(crate) struct FeedFile {
    /// When zKillboard uploaded it.
    pub uploaded_at: Option<Timestamp>,
    /// The kill, or which field is missing or wrong.
    pub kill: Result<Kill, &'static str>,
}

/// The fields used. Each is any JSON value here, so that one of the wrong
/// type spoils only itself.
#[derive(Deserialize)]
struct RawFile {
    sequence_id: u64,
    #[serde(default)]
    uploaded_at: Value,
    #[serde(default)]
    killmail_id: Value,
    esi: Option<RawKillmail>,
    zkb: Option<RawMarks>,
}

#[derive(Deserialize)]
struct RawKillmail {
    #[serde(default)]
    killmail_time: Value,
    #[serde(default)]
    solar_system_id: Value,
    victim: Option<RawVictim>,
}

#[derive(Deserialize)]
struct RawVictim {
    #[serde(default)]
    ship_type_id: Value,
}

#[derive(Deserialize)]
struct RawMarks {
    #[serde(default)]
    npc: Value,
    #[serde(default, rename = "totalValue")]
    total_value: Value,
}

/// The pointer: the newest file's number.
#[derive(Deserialize)]
struct Pointer {
    sequence: u64,
}

/// `body` as the pointer, or `None` if it isn't.
pub(crate) fn parse_pointer(body: &[u8]) -> Option<u64> {
    let pointer: Pointer = serde_json::from_slice(body).ok()?;
    Some(pointer.sequence)
}

/// `body` as the file under `number`, or `None` if it isn't that file.
pub(crate) fn parse(body: &[u8], number: u64) -> Option<FeedFile> {
    let raw: RawFile = serde_json::from_slice(body).ok()?;
    if raw.sequence_id != number {
        return None;
    }
    Some(FeedFile {
        uploaded_at: raw
            .uploaded_at
            .as_i64()
            .and_then(|seconds| seconds.checked_mul(1000))
            .map(Timestamp),
        kill: kill(&raw),
    })
}

fn kill(raw: &RawFile) -> Result<Kill, &'static str> {
    let killmail = raw.esi.as_ref().ok_or("esi")?;
    let victim = killmail.victim.as_ref().ok_or("esi.victim")?;
    let marks = raw.zkb.as_ref();
    let killed_at = killmail
        .killmail_time
        .as_str()
        .and_then(|text| humantime::parse_rfc3339(text).ok())
        .ok_or("esi.killmail_time")?;
    Ok(Kill {
        id: KillmailId(raw.killmail_id.as_u64().ok_or("killmail_id")?),
        system: SystemId(id(&killmail.solar_system_id).ok_or("esi.solar_system_id")?),
        killed_at: timestamp(killed_at),
        ship_type: id(&victim.ship_type_id).ok_or("esi.victim.ship_type_id")?,
        npc_only: marks.is_some_and(|marks| marks.npc == Value::Bool(true)),
        isk: marks
            .and_then(|marks| marks.total_value.as_f64())
            .filter(|isk| *isk >= 0.0)
            .map(|isk| isk.round() as u64),
    })
}

fn id(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

pub(crate) fn timestamp(at: SystemTime) -> Timestamp {
    let millis = match at.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    };
    Timestamp(millis)
}
