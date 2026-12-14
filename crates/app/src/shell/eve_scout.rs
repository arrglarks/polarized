//! EVE-Scout's feed (spec #131 §1, §12.4–12.5): polled on one 5-minute
//! tick for the whole installation, its freshness pushed in the
//! `installation` topic for the header chip. Nothing is written to any map
//! yet; the newest good copy is kept for the import (#235).

use std::sync::Arc;
use std::time::SystemTime;

use polarized_eve_scout::{FeedCopy, Polled};

use super::{POLL_TICK, Shared, Shell, Sink};
use crate::topic::EveScoutState;

impl<S: Sink> Shell<S> {
    /// Fetches EVE-Scout's feed as at `at`, if it is due (once every
    /// [`polarized_eve_scout::POLL_INTERVAL`] for the installation), and
    /// pushes the `installation` topic if its freshness changed.
    /// [`start_eve_scout`](Self::start_eve_scout) does this every
    /// [`POLL_TICK`].
    pub async fn poll_eve_scout_at(&self, at: SystemTime) {
        self.shared.poll_eve_scout(at).await
    }

    /// Polls EVE-Scout's feed every [`POLL_TICK`] until shutdown. Each poll
    /// fetches only when due.
    pub fn start_eve_scout(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.poll_eve_scout(SystemTime::now()).await;
                tokio::time::sleep(POLL_TICK).await;
            }
        }));
    }

    /// The newest good copy of EVE-Scout's feed since launch: its checked
    /// entries and when EVE-Scout generated it.
    pub fn eve_scout_copy(&self) -> Option<Arc<FeedCopy>> {
        self.shared.eve_scout.latest()
    }
}

impl<S: Sink> Shared<S> {
    async fn poll_eve_scout(&self, at: SystemTime) {
        if self.eve_scout.poll(at).await == Polled::NotDue {
            return;
        }
        let state = EveScoutState::from(self.eve_scout.freshness());
        let mut model = self.model();
        if model.eve_scout != state {
            model.eve_scout = state;
            self.sink.emit(&model.installation());
        }
    }
}
