//! Passing kills on between the members of a map (spec #382 §4, ADR 0019):
//! what one session sends its peer.
//!
//! A session sends the map's kills that its peer hasn't got: all of them
//! when the two connect, then each new one, whoever it came from. The number
//! the feed was read up to goes with the last of them, so a peer that has it
//! has the kills up to it too (ADR 0020).
//!
//! That holds only while the peer keeps what it is sent. A member that drops
//! kills which may be real, for the pace or because of its clock, takes no
//! number from that peer until it has the kills some other way
//! ([`PeerHas::dropped`]).

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use polarized_core::{KillmailId, Timestamp};
use polarized_net::{FrameError, KillNews, MAX_KILLS_PER_MESSAGE, PeerMsg, write_msg};
use tokio::io::AsyncWrite;
use tokio::time::Instant;

use crate::kills::{Kills, MAX_KILL_AHEAD, MAX_KILLS};
use crate::pace::Pace;

/// Past a burst of [`KILLS_BURST`], a peer's kill messages that come faster
/// than one per this long are dropped.
pub const KILLS_INTERVAL: Duration = Duration::from_secs(1);
/// How many kill messages a peer may send back to back before
/// [`KILLS_INTERVAL`] applies.
pub const KILLS_BURST: u32 = 25;

/// Past a burst of [`KILLS_SENT_BURST`], a peer is sent one kill message per
/// this long. What comes up in between goes together in the next one.
///
/// Both are well under what the peer takes. A message it drops is never sent
/// again, and Tor can deliver several at once that were sent apart.
pub const KILLS_SENT_INTERVAL: Duration = Duration::from_secs(2);
/// How many kill messages a peer is sent back to back before
/// [`KILLS_SENT_INTERVAL`] applies.
pub const KILLS_SENT_BURST: u32 = 15;

/// How far past [`MAX_KILL_AHEAD`] a kill has to be dated before it says that
/// the clock here is behind. A made-up one can be passed on by an honest
/// member whose clock is ahead of this one by a little, which is no reason
/// for this member to read the feed too.
const CLOCKS_DIFFER: Duration = Duration::from_secs(60);

/// The pace at which a session takes its peer's kill messages.
pub(crate) fn pace_received() -> Pace {
    Pace::new(KILLS_INTERVAL, KILLS_BURST)
}

/// What a session's peer has of the map's kills, as it sent them or was
/// sent them in this session.
#[derive(Debug, Default)]
pub(crate) struct PeerHas(Mutex<Has>);

#[derive(Debug, Default)]
struct Has {
    /// Including those about to be sent.
    kills: HashSet<KillmailId>,
    number: Option<u64>,
    /// Why the peer's numbers don't count, if so.
    dropped: Option<Dropped>,
}

/// Kills of a peer that this member dropped, though they may be real.
#[derive(Debug, Clone, Copy)]
enum Dropped {
    /// They came too fast: this [loss](Kills::note_loss). Reading the feed
    /// to its end makes up for it.
    TooFast(u64),
    /// They are from the future by the clock here, which must be behind. So
    /// more will follow, for as long as the session lasts.
    Ahead,
}

impl PeerHas {
    /// `news` of the peer came too fast, and is dropped by the map, which
    /// has `held`.
    pub fn dropped(&self, news: &KillNews, held: &mut Kills, now: Timestamp) {
        if held.missing(&news.kills, now).next().is_some() {
            let mut has = self.lock();
            if !matches!(has.dropped, Some(Dropped::Ahead)) {
                has.dropped = Some(Dropped::TooFast(held.note_loss()));
            }
        }
    }

    /// Whether the map, which has `held`, can take the number of `news`:
    /// whether it has all the kills the peer sent up to it.
    pub fn number_counts(&self, news: &KillNews, held: &Kills, now: Timestamp) -> bool {
        let latest = now.0.saturating_add(MAX_KILL_AHEAD.as_millis() as i64);
        let latest = Timestamp(latest.saturating_add(CLOCKS_DIFFER.as_millis() as i64));
        let mut has = self.lock();
        let mut ahead = news.kills.iter().filter(|kill| kill.killed_at > latest);
        if ahead.any(|kill| !held.contains(kill.id)) {
            has.dropped = Some(Dropped::Ahead);
        }
        match has.dropped {
            Some(Dropped::TooFast(loss)) if held.is_made_good(loss) => {
                has.dropped = None;
                true
            }
            Some(_) => false,
            None => true,
        }
    }

    /// The peer sent `news`, which left the map with `held`.
    pub fn sent_us(&self, news: &KillNews, held: &Kills) {
        let mut has = self.lock();
        // Only those held, or a peer could fill the memory with others.
        let kept = news.kills.iter().map(|kill| kill.id);
        has.kills.extend(kept.filter(|id| held.contains(*id)));
        let number = news.number.filter(|number| !held.is_made_up(*number));
        has.number = has.number.max(number);
    }

    fn lock(&self) -> MutexGuard<'_, Has> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What a session still has to send its peer.
pub(crate) struct KillsToSend<'a> {
    peer_has: &'a PeerHas,
    /// The kills themselves: the map can drop one before its turn comes.
    kills: Kills,
    number: Option<u64>,
    pace: Pace,
}

impl<'a> KillsToSend<'a> {
    pub fn new(peer_has: &'a PeerHas) -> Self {
        Self {
            peer_has,
            kills: Kills::default(),
            number: None,
            pace: Pace::new(KILLS_SENT_INTERVAL, KILLS_SENT_BURST),
        }
    }

    /// Adds what the peer doesn't have of `held`, the map's kills now.
    pub fn take_in(&mut self, held: &Kills) {
        let mut has = self.peer_has.lock();
        for kill in held.held() {
            if has.kills.insert(kill.id) {
                self.kills.put(*kill);
            }
        }
        if has.kills.len() > 2 * MAX_KILLS {
            has.kills.retain(|id| held.contains(*id));
        }
        // Or it would be sent no number until the real ones passed that one.
        if has.number.is_some_and(|number| held.is_made_up(number)) {
            has.number = None;
        }
        self.number = held.number();
    }

    /// When the next message goes, if there is anything to send.
    pub fn due(&self) -> Option<Instant> {
        let any = !self.kills.is_empty() || self.number > self.peer_has.lock().number;
        any.then(|| self.pace.wait_until().unwrap_or_else(Instant::now))
    }

    /// Sends the next message: the latest kills first, and the number once
    /// no kill is left.
    pub async fn send<W>(&mut self, w: &mut W) -> Result<(), FrameError>
    where
        W: AsyncWrite + Unpin,
    {
        let next = std::iter::from_fn(|| self.kills.pop_latest());
        let mut kills: Vec<_> = next.take(MAX_KILLS_PER_MESSAGE).collect();
        loop {
            let last = self.kills.is_empty();
            let number = self.number.filter(|_| last);
            let msg = PeerMsg::Kills(KillNews {
                kills: kills.clone(),
                number: number.filter(|n| Some(*n) > self.peer_has.lock().number),
            });
            match write_msg(w, &msg).await {
                // As many kills always fit as they are encoded now.
                Err(FrameError::TooLarge { .. }) if kills.len() > 1 => {
                    for kill in kills.split_off(kills.len() / 2) {
                        self.kills.put(kill);
                    }
                }
                written => {
                    self.pace.count_one();
                    let mut has = self.peer_has.lock();
                    has.number = has.number.max(number);
                    return written;
                }
            }
        }
    }
}
