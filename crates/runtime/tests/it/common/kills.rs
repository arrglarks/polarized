//! Kills, and the messages peers send them in.

use std::time::{Duration, SystemTime};

use polarized_core::{Kill, KillmailId, SystemId, Timestamp};
use polarized_net::{KillNews, PeerMsg};

use super::FakePeer;

/// The time now, in whole seconds as kills are sent.
pub fn now() -> SystemTime {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    SystemTime::UNIX_EPOCH + Duration::from_secs(since.as_secs())
}

/// Kill `id`, a Rifter in J150625.
pub fn kill_at(id: u64, killed_at: SystemTime) -> Kill {
    Kill {
        id: KillmailId(id),
        system: SystemId(31_001_827),
        killed_at: Timestamp::from(killed_at),
        ship_type: 587,
        npc_only: false,
        isk: Some(1_000_000),
    }
}

pub fn news(kills: &[Kill], number: Option<u64>) -> PeerMsg {
    PeerMsg::Kills(KillNews {
        kills: kills.to_vec(),
        number,
    })
}

/// The next kill message to `peer`.
pub async fn next_kills(peer: &mut FakePeer) -> KillNews {
    loop {
        if let PeerMsg::Kills(news) = peer.reader.read().await.unwrap() {
            return news;
        }
    }
}

pub fn ids(news: &KillNews) -> Vec<u64> {
    news.kills.iter().map(|k| k.id.0).collect()
}
