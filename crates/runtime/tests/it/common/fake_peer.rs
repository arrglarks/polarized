//! A peer driven by hand, message by message.

use polarized_core::SigningKey;
use polarized_net::{
    BoxFuture, FrameReader, GateReason, GateStep, Membership, OnlineEntry, PeerMsg, Presence,
    PresenceSnapshot, write_msg,
};
use polarized_runtime::{
    BoxedStream, CharacterPresence, Member, MemoryNetwork, OnionAddr, Transport,
};
use tokio::io::{ReadHalf, WriteHalf};

/// The gate step of a peer that shows these tokens and lets anyone in.
struct Shows(Vec<String>);

impl GateStep for Shows {
    fn tokens(&mut self) -> BoxFuture<'_, Vec<String>> {
        let tokens = self.0.clone();
        Box::pin(async move { tokens })
    }

    fn check(&mut self, _: Vec<String>) -> BoxFuture<'_, Result<Vec<u64>, GateReason>> {
        Box::pin(async { Ok(vec![1]) })
    }
}

/// A peer driven by hand: it passes the handshake with the map's secret,
/// then reads and writes frames directly.
pub struct FakePeer {
    pub addr: OnionAddr,
    /// The member it is connected to.
    pub target: OnionAddr,
    pub reader: FrameReader<ReadHalf<BoxedStream>>,
    pub writer: WriteHalf<BoxedStream>,
    /// The run its reports are from.
    pub run: u64,
    pub seq: u64,
}

/// What a member reported of itself.
#[derive(Debug, Clone, PartialEq)]
pub struct SelfReport {
    pub seq: u64,
    pub characters: Vec<CharacterPresence>,
    /// It is gone.
    pub gone: bool,
}

/// An entry of the online list for the member at `addr`, with a report made
/// just now.
pub fn listed(addr: &OnionAddr, (run, seq): (u64, u64), presence: Presence) -> OnlineEntry {
    OnlineEntry {
        member: addr.public_key(),
        age_ms: 0,
        snapshot: PresenceSnapshot { run, seq, presence },
    }
}

impl FakePeer {
    pub async fn connect(network: &MemoryNetwork, to: &Member, nickname: &str) -> Self {
        Self::connect_with(network, to, nickname, Vec::new()).await
    }

    /// [`connect`](Self::connect) to a member of a gated map with an owner
    /// key, showing `tokens` as its gate tokens.
    pub async fn connect_with(
        network: &MemoryNetwork,
        to: &Member,
        nickname: &str,
        tokens: Vec<String>,
    ) -> Self {
        let invite = to.invite().await.unwrap();
        let target = invite.addresses()[0].clone();
        let addr = MemoryNetwork::address_of(nickname);
        let stream = network
            .transport()
            .dial(invite.map_id(), &target)
            .await
            .unwrap();
        let key = SigningKey::generate();
        let me = Membership::for_map(
            invite.map_id(),
            invite.secret(),
            invite.policy(),
            invite.owner_key().map(|owner| (owner, &key)),
            addr.clone(),
        );
        let mut gate = Shows(tokens);
        let accepted = polarized_net::dial_gated(stream, &me, &target, to.epoch(), &mut gate)
            .await
            .unwrap();
        let (reader, writer) = tokio::io::split(accepted.stream);
        Self {
            addr,
            target,
            reader: FrameReader::new(reader),
            writer,
            run: 1,
            seq: 0,
        }
    }

    /// The next entries of the online list, skipping other messages. `None`
    /// once the member closed the stream.
    pub async fn next_online(&mut self) -> Option<Vec<OnlineEntry>> {
        loop {
            match self.reader.read().await {
                Ok(PeerMsg::Online(entries)) => return Some(entries),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }

    /// The member's next report of itself, skipping the rest. `None` once it
    /// closed the stream.
    pub async fn next_presence(&mut self) -> Option<SelfReport> {
        loop {
            let entries = self.next_online().await?;
            let own = self.target.public_key();
            if let Some(entry) = entries.into_iter().find(|e| e.member == own) {
                let seq = entry.snapshot.seq;
                let (characters, gone) = match entry.snapshot.presence {
                    Presence::Online(characters) => (characters, false),
                    Presence::Gone => (Vec::new(), true),
                };
                return Some(SelfReport {
                    seq,
                    characters,
                    gone,
                });
            }
        }
    }

    /// Reports itself.
    pub async fn send_presence(&mut self, characters: Vec<CharacterPresence>) {
        let own = self.own_entry(Presence::Online(characters));
        self.send_online(vec![own]).await;
    }

    /// Its next report of itself.
    pub fn own_entry(&mut self, presence: Presence) -> OnlineEntry {
        self.seq += 1;
        listed(&self.addr, (self.run, self.seq), presence)
    }

    pub async fn send_online(&mut self, entries: Vec<OnlineEntry>) {
        self.send_msg(&PeerMsg::Online(entries)).await;
    }

    pub async fn send_msg(&mut self, msg: &PeerMsg) {
        write_msg(&mut self.writer, msg).await.unwrap();
    }
}
