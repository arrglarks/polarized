//! Presence between the members of a map (Decide: presence, #30).
//!
//! Display only and in memory only: nothing here ever touches the map's
//! document or its files.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use polarized_core::Timestamp;
use polarized_net::{
    CharacterPresence, FrameError, OnionAddr, PeerMsg, PresenceSnapshot, Reported, Ship, write_msg,
};
use polarized_store::{PresenceShown, ShipShown};
use tokio::io::AsyncWrite;
use tokio::time::Instant;

use crate::now;

/// The shortest time between two snapshots sent to a peer: changes within
/// it are combined. Peers drop snapshots that come faster than this, after
/// a burst of [`PRESENCE_BURST`].
pub const PRESENCE_INTERVAL: Duration = Duration::from_secs(1);
/// How many snapshots a peer may send back to back before the rest that
/// come faster than one per [`PRESENCE_INTERVAL`] are dropped.
pub const PRESENCE_BURST: u32 = 3;
/// Unchanged presence is sent again this long after the last snapshot.
pub const PRESENCE_HEARTBEAT: Duration = Duration::from_secs(60);
/// A peer's characters are stale this long after its last snapshot (or as
/// soon as its connection drops).
pub const PRESENCE_STALE_AFTER: Duration = Duration::from_secs(150);
/// A peer's characters are removed this long after its last snapshot.
pub const PRESENCE_EXPIRES_AFTER: Duration = Duration::from_secs(600);
/// Ship names are cut to this many bytes before they are sent.
pub const MAX_SHIP_NAME: usize = 64;

/// One of a peer's characters, as seen on [`Member::presence`].
///
/// [`Member::presence`]: crate::Member::presence
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerCharacter {
    /// The peer whose snapshot this came from. If several peers report the
    /// character: one that isn't stale before a stale one, then one that has
    /// it online, then the one whose report of it changed last.
    pub peer: OnionAddr,
    pub character: CharacterPresence,
    /// When that snapshot arrived, by this machine's clock.
    pub last_heard_at: Timestamp,
    /// Nothing heard from the peer for [`PRESENCE_STALE_AFTER`], or its
    /// connection dropped. Stale characters are still listed until
    /// [`PRESENCE_EXPIRES_AFTER`].
    pub stale: bool,
}

/// Cuts ship names to [`MAX_SHIP_NAME`] bytes.
pub(crate) fn tidy(mut characters: Vec<CharacterPresence>) -> Vec<CharacterPresence> {
    for character in &mut characters {
        if let Reported::Known(Ship {
            name: Some(name), ..
        }) = &mut character.ship
            && name.len() > MAX_SHIP_NAME
        {
            let mut end = MAX_SHIP_NAME;
            while !name.is_char_boundary(end) {
                end -= 1;
            }
            name.truncate(end);
        }
    }
    characters
}

/// `character` as the map's peers get it: what `shown` hides is
/// [`Reported::Hidden`], whether it was known or not, so peers can't tell
/// a hidden ship from one not polled yet.
pub(crate) fn as_shown(
    mut character: CharacterPresence,
    shown: PresenceShown,
) -> CharacterPresence {
    if !shown.location {
        character.system = Reported::Hidden;
    }
    match shown.ship {
        ShipShown::WithName => {}
        ShipShown::WithoutName => {
            if let Reported::Known(ship) = &mut character.ship {
                ship.name = None;
            }
        }
        ShipShown::Hidden => character.ship = Reported::Hidden,
    }
    character
}

/// Writes one snapshot. If it is too big for a presence frame, characters
/// are left off the end until it fits.
pub(crate) async fn send_snapshot<W>(
    w: &mut W,
    seq: u64,
    characters: Vec<CharacterPresence>,
) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    let mut msg = PeerMsg::Presence(PresenceSnapshot { seq, characters });
    loop {
        match write_msg(w, &msg).await {
            Err(FrameError::TooLarge { .. }) => match &mut msg {
                PeerMsg::Presence(s) if !s.characters.is_empty() => {
                    s.characters.pop();
                }
                _ => return Err(FrameError::Malformed),
            },
            result => return result,
        }
    }
}

/// Which of one session's incoming snapshots are taken: in order, and no
/// faster than one per [`PRESENCE_INTERVAL`] after a burst of
/// [`PRESENCE_BURST`].
#[derive(Debug, Default)]
pub(crate) struct Admission {
    last_seq: Option<u64>,
    /// Each taken snapshot moves this one interval on (never from before
    /// now); a snapshot is dropped while it is a whole burst ahead.
    busy_until: Option<Instant>,
}

impl Admission {
    pub fn admit(&mut self, snapshot: &PresenceSnapshot) -> bool {
        if self.last_seq.is_some_and(|last| snapshot.seq <= last) {
            return false;
        }
        let now = Instant::now();
        let busy_until = self.busy_until.map_or(now, |t| t.max(now));
        if busy_until - now >= PRESENCE_INTERVAL * PRESENCE_BURST {
            return false;
        }
        self.busy_until = Some(busy_until + PRESENCE_INTERVAL);
        self.last_seq = Some(snapshot.seq);
        true
    }
}

/// Each peer's latest snapshot, as the map's network task keeps it.
#[derive(Debug, Default)]
pub(crate) struct PresenceBook {
    peers: BTreeMap<OnionAddr, Heard>,
}

#[derive(Debug)]
struct Heard {
    /// All of the peer's last snapshot, also what isn't shown now.
    characters: Vec<Report>,
    /// In a gated map, the peer's characters that pass: only they are shown
    /// (ADR 0014).
    passing: Option<BTreeSet<u64>>,
    /// When the peer's last snapshot arrived.
    at: Instant,
    at_wall: Timestamp,
    disconnected: bool,
}

/// What one peer says about one character.
#[derive(Debug)]
struct Report {
    character: CharacterPresence,
    /// When a snapshot from the peer first said this. Repeats don't count.
    changed_at: Instant,
}

impl Heard {
    fn is_stale(&self, now: Instant) -> bool {
        self.disconnected || now >= self.at + PRESENCE_STALE_AFTER
    }

    fn shown(&self) -> impl Iterator<Item = &Report> {
        self.characters.iter().filter(|r| {
            let passing = self.passing.as_ref();
            passing.is_none_or(|p| p.contains(&r.character.character_id))
        })
    }
}

impl PresenceBook {
    /// A snapshot from `peer` arrived: it replaces the peer's last one. In a
    /// gated map, only the characters in `passing` are shown.
    pub fn heard(
        &mut self,
        peer: OnionAddr,
        snapshot: PresenceSnapshot,
        passing: Option<BTreeSet<u64>>,
    ) {
        let at = Instant::now();
        let before = self
            .peers
            .remove(&peer)
            .map_or(Vec::new(), |h| h.characters);
        let characters = snapshot
            .characters
            .into_iter()
            .map(|character| Report {
                changed_at: before
                    .iter()
                    .find(|r| r.character == character)
                    .map_or(at, |r| r.changed_at),
                character,
            })
            .collect();
        self.peers.insert(
            peer,
            Heard {
                characters,
                passing,
                at,
                at_wall: now(),
                disconnected: false,
            },
        );
    }

    /// `peer`'s connection dropped: its characters are stale from now on.
    pub fn disconnected(&mut self, peer: &OnionAddr) {
        if let Some(heard) = self.peers.get_mut(peer) {
            heard.disconnected = true;
        }
    }

    /// In a gated map, `peer`'s characters in `passing` pass now: only they
    /// are shown. The rest are kept, so one that passes again is shown as
    /// the peer last reported it. `true` if that changed what is shown.
    pub fn show_only(&mut self, peer: &OnionAddr, passing: &BTreeSet<u64>) -> bool {
        let Some(heard) = self.peers.get_mut(peer) else {
            return false;
        };
        let ids = |heard: &Heard| -> Vec<u64> {
            heard.shown().map(|r| r.character.character_id).collect()
        };
        let before = ids(heard);
        heard.passing = Some(passing.clone());
        ids(heard) != before
    }

    /// When the view next changes by itself (a peer going stale or expiring).
    pub fn next_deadline(&self) -> Option<Instant> {
        let now = Instant::now();
        self.peers
            .values()
            .map(|h| {
                if h.is_stale(now) {
                    h.at + PRESENCE_EXPIRES_AFTER
                } else {
                    h.at + PRESENCE_STALE_AFTER
                }
            })
            .min()
    }

    /// Forgets peers not heard from for [`PRESENCE_EXPIRES_AFTER`].
    pub fn expire(&mut self) {
        let now = Instant::now();
        self.peers
            .retain(|_, h| now < h.at + PRESENCE_EXPIRES_AFTER);
    }

    /// Every peer's characters that are shown, by character ID, each once. If
    /// several peers report one, such as one person's two installations,
    /// [`PeerCharacter::peer`] says which report is taken. It goes by when a
    /// report last changed, not when it arrived, so a peer that only repeats
    /// itself never undoes another's newer change (#681).
    pub fn view(&self) -> Vec<PeerCharacter> {
        let now = Instant::now();
        let mut best: BTreeMap<u64, ((bool, bool, Instant), PeerCharacter)> = BTreeMap::new();
        for (peer, heard) in &self.peers {
            let stale = heard.is_stale(now);
            for report in heard.shown() {
                let id = report.character.character_id;
                let rank = (!stale, report.character.online, report.changed_at);
                if best.get(&id).is_some_and(|(other, _)| *other >= rank) {
                    continue;
                }
                let shown = PeerCharacter {
                    peer: peer.clone(),
                    character: report.character.clone(),
                    last_heard_at: heard.at_wall,
                    stale,
                };
                best.insert(id, (rank, shown));
            }
        }
        best.into_values().map(|(_, c)| c).collect()
    }
}
