//! Names of characters, corporations and alliances from ESI's public
//! `/universe/names`, for topics that show IDs ESI hands out (a gated map's
//! policy and its peers' gate characters). A topic asks for the names it
//! lacks and is pushed again once they arrive.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use polarized_runtime::LookupUnreachable;

use super::{Shared, Sink, gate};

/// How long after ESI couldn't be reached names are asked for again.
const RETRY: Duration = Duration::from_secs(60);

/// The names known so far, and those topics wait for.
#[derive(Debug, Default)]
pub(super) struct EsiNames {
    known: BTreeMap<u32, String>,
    /// Asked for, and not looked up yet.
    wanted: BTreeSet<u32>,
    /// ESI knows no such ID: never asked for again.
    unknown: BTreeSet<u32>,
}

impl EsiNames {
    /// `id`'s name if it is known; otherwise it is asked for (see
    /// [`Shared::names_wanted`]).
    pub fn get(&mut self, id: u64) -> Option<String> {
        let id = u32::try_from(id).ok()?;
        if let Some(name) = self.known.get(&id) {
            return Some(name.clone());
        }
        if !self.unknown.contains(&id) {
            self.wanted.insert(id);
        }
        None
    }

    /// Whether some name is waited for.
    pub fn waiting(&self) -> bool {
        !self.wanted.is_empty()
    }
}

/// Looks up the names topics wait for, each time they ask, and pushes the
/// `active_map_peers` topic again once they are known. While ESI can't be
/// reached, it tries again every [`RETRY`].
pub(super) async fn resolve_names<S: Sink>(shared: Arc<Shared<S>>) {
    loop {
        shared.names_wanted.notified().await;
        loop {
            let ids: Vec<u32> = shared.esi_names().wanted.iter().copied().collect();
            if ids.is_empty() {
                break;
            }
            match gate::names(&shared.poller, &ids).await {
                Ok(found) => {
                    let mut names = shared.esi_names();
                    for id in ids {
                        names.wanted.remove(&id);
                        match found.get(&id) {
                            Some(name) => {
                                names.known.insert(id, name.clone());
                            }
                            None => {
                                names.unknown.insert(id);
                            }
                        }
                    }
                }
                Err(LookupUnreachable) => {
                    tokio::time::sleep(RETRY).await;
                    continue;
                }
            }
            let model = shared.model();
            shared.sink.emit(&shared.peers_topic(&model));
        }
    }
}
