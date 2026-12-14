//! EVE-Scout's feed (spec #131 §1, §12.4–12.5): polled on one 5-minute
//! tick for the whole installation, its freshness pushed in the
//! `installation` topic for the header chip. Each good copy is imported
//! into every map (§2.3–§5.1, §11.2, #235), as imported connections.

use std::sync::Arc;
use std::time::SystemTime;

use polarized_eve_scout::{Entry, FeedCopy, Polled};
use polarized_runtime::{Member, Verdict};

use super::{POLL_TICK, Shared, Shell, Sink, timestamp};
use crate::affiliation::EsiAffiliations;
use crate::topic::{EveScoutState, Notice};

impl<S: Sink> Shell<S> {
    /// Fetches EVE-Scout's feed as at `at`, if it is due (once every
    /// [`polarized_eve_scout::POLL_INTERVAL`] for the installation), pushes
    /// the `installation` topic if its freshness changed, and imports a
    /// good copy into every map.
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
        let polled = self.eve_scout.poll(at).await;
        if polled == Polled::NotDue {
            return;
        }
        let state = EveScoutState::from(self.eve_scout.freshness());
        {
            let mut model = self.model();
            if model.eve_scout != state {
                model.eve_scout = state;
                self.sink.emit(&model.installation());
            }
        }
        if let Polled::Fetched(copy) = polled {
            self.import_eve_scout(&copy, at).await;
        }
    }

    /// Imports `copy` into every map this installation may import into.
    /// A written import reaches the view through the map's status watcher.
    async fn import_eve_scout(&self, copy: &FeedCopy, at: SystemTime) {
        let entries: Arc<[Entry]> = copy.entries.clone().into();
        for member in self.installation.members() {
            if !self.may_import(&member, at).await {
                continue;
            }
            match member
                .import_eve_scout(entries.clone(), timestamp(at))
                .await
            {
                Ok(plan) => {
                    let created = plan.created().count();
                    if created > 0 {
                        eprintln!(
                            "imported {created} EVE-Scout connection(s) into map {}",
                            member.map_id()
                        );
                    }
                }
                Err(e) => self.sink.emit(&Notice::BackgroundFailure {
                    message: format!("EVE-Scout's connections couldn't be imported: {e}"),
                }),
            }
        }
    }

    /// Whether this installation imports into `member`'s map (spec #131
    /// §11.2): always into an open map, and into a gated one only while a
    /// gate character switched on for it passes its access policy (checked
    /// through the map's affiliation cache, so ESI is asked only when an
    /// answer is stale).
    async fn may_import(&self, member: &Member, at: SystemTime) -> bool {
        if member.policy().is_none() {
            return true;
        }
        let switched_on = member.switched_on();
        if switched_on.is_empty() {
            return false;
        }
        let lookup = EsiAffiliations(&*self.poller);
        match member.check_affiliations(&lookup, &switched_on, at).await {
            Ok(Some(checked)) => checked.values().any(|c| c.verdict == Verdict::Passes),
            Ok(None) => true,
            Err(_) => false,
        }
    }
}
