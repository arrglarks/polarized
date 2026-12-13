//! Wall-clock times as a map's files keep them: Unix milliseconds.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `at` in Unix milliseconds (0 before the epoch).
pub(crate) fn millis(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, millis_of)
}

/// `d` in milliseconds.
pub(crate) fn millis_of(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// The time `ms` Unix milliseconds stand for.
pub(crate) fn from_millis(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}

/// `at` cut to the millisecond, as it is kept on disk.
pub(crate) fn to_the_millisecond(at: SystemTime) -> SystemTime {
    from_millis(millis(at))
}
