//! A peer driven by hand, message by message.

use polarized_core::SigningKey;
use polarized_net::{
    BoxFuture, FrameReader, GateReason, GateStep, Membership, PeerMsg, PresenceSnapshot, write_msg,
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
    pub reader: FrameReader<ReadHalf<BoxedStream>>,
    pub writer: WriteHalf<BoxedStream>,
    pub seq: u64,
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
            reader: FrameReader::new(reader),
            writer,
            seq: 0,
        }
    }

    /// The next presence snapshot, skipping the rest. `None` once the member closed the
    /// stream.
    pub async fn next_presence(&mut self) -> Option<PresenceSnapshot> {
        loop {
            match self.reader.read().await {
                Ok(PeerMsg::Presence(snapshot)) => return Some(snapshot),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }

    pub async fn send_presence(&mut self, characters: Vec<CharacterPresence>) {
        self.seq += 1;
        let msg = PeerMsg::Presence(PresenceSnapshot {
            seq: self.seq,
            characters,
        });
        self.send_msg(&msg).await;
    }

    pub async fn send_msg(&mut self, msg: &PeerMsg) {
        write_msg(&mut self.writer, msg).await.unwrap();
    }
}
