//! Passing the online list on between the members of a map (ADR 0022): what
//! one session sends its peer.
//!
//! A session sends the reports that are news to its peer: all of them when
//! the two connect, then each newer one, whoever it came from. One that the
//! peer sent, or a newer one, is never sent back to it.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use polarized_net::{
    FrameError, MAX_ONLINE_ENTRIES, MAX_ONLINE_FRAME, OnionAddr, OnlineEntry, PeerMsg, write_msg,
};
use tokio::io::AsyncWrite;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::pace::Pace;
use crate::presence::{MAX_LISTED, Order, PRESENCE_BURST, PRESENCE_INTERVAL, PresenceBook};

/// What a message takes besides its entries, at most: its type, and how many
/// entries there are.
const OVERHEAD: usize = 8;

/// The pace at which a session takes its peer's online messages.
pub(crate) fn pace_received() -> Pace {
    Pace::new(PRESENCE_INTERVAL, PRESENCE_BURST)
}

/// Which report of each member a session's peer has, as it sent them or was
/// sent them in this session.
#[derive(Debug, Default)]
pub(crate) struct ReportsHeld(Mutex<BTreeMap<OnionAddr, Order>>);

impl ReportsHeld {
    /// The peer sent `entries`.
    pub fn sent_us(&self, entries: &[OnlineEntry]) {
        let mut held = self.lock();
        for entry in entries {
            let addr = OnionAddr::from_public_key(entry.member);
            let order = (entry.snapshot.run, entry.snapshot.seq);
            let held = held.entry(addr).or_default();
            *held = order.max(*held);
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<OnionAddr, Order>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What a session still has to send its peer.
pub(crate) struct ReportsToSend<'a> {
    peer_has: &'a ReportsHeld,
    book: watch::Receiver<PresenceBook>,
    any: bool,
    sent_at: Option<Instant>,
}

impl<'a> ReportsToSend<'a> {
    pub fn new(peer_has: &'a ReportsHeld, mut book: watch::Receiver<PresenceBook>) -> Self {
        book.mark_changed();
        Self {
            peer_has,
            book,
            any: false,
            sent_at: None,
        }
    }

    /// Waits until the list changes, and looks for news in it.
    pub async fn changed(&mut self) -> Result<(), watch::error::RecvError> {
        self.book.changed().await?;
        self.look();
        Ok(())
    }

    fn look(&mut self) {
        let book = self.book.borrow_and_update();
        self.any = book.has_news_for(&self.peer_has.lock());
    }

    /// When the next message goes, if there is anything to send.
    pub fn due(&self) -> Option<Instant> {
        let soonest = self.sent_at.map(|at| at + PRESENCE_INTERVAL);
        self.any.then(|| soonest.unwrap_or_else(Instant::now))
    }

    /// Sends what is news to the peer, as much as fits in one message. The
    /// rest goes in the next.
    pub async fn send<W>(&mut self, w: &mut W) -> Result<(), FrameError>
    where
        W: AsyncWrite + Unpin,
    {
        let mut entries = Vec::new();
        {
            let book = self.book.borrow_and_update();
            let mut held = self.peer_has.lock();
            let mut bytes = OVERHEAD;
            let mut news = Vec::new();
            for (order, entry) in book.news_for(&held).take(MAX_ONLINE_ENTRIES) {
                bytes += entry.encoded_len();
                if bytes > MAX_ONLINE_FRAME {
                    break;
                }
                news.push((OnionAddr::from_public_key(entry.member), order));
                entries.push(entry);
            }
            held.extend(news);
            // The peer can list any number of members that this one doesn't
            // take in.
            if held.len() > 2 * MAX_LISTED {
                held.retain(|addr, _| book.holds(addr));
            }
        }
        self.look();
        if entries.is_empty() {
            return Ok(());
        }
        self.sent_at = Some(Instant::now());
        write_msg(w, &PeerMsg::Online(entries)).await
    }

    /// Tells the peer that this member is gone.
    pub async fn say_goodbye<W>(&self, w: &mut W) -> Result<(), FrameError>
    where
        W: AsyncWrite + Unpin,
    {
        let goodbye = self.book.borrow().goodbye();
        write_msg(w, &PeerMsg::Online(goodbye.into_iter().collect())).await
    }
}
