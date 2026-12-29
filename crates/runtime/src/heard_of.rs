//! The addresses a member saves for a map besides its known peers (ADR
//! 0022): members it has only heard of from others. After a restart it can
//! still find the map through them when none of its known peers is online.
//!
//! Peers can make addresses up, so of those that only one peer has listed,
//! at most [`MAX_FROM_ONE_PEER`] are kept per peer, and a new address never
//! takes the place of one that is on the online list now. Known peers are
//! kept apart, where nothing heard here can push them out; only when they
//! were seen online is noted here.

use std::collections::BTreeMap;
use std::time::Duration;

use polarized_core::Timestamp;
use polarized_net::OnionAddr;
use polarized_store::{MapRecord, SeenOnline};
use tokio::time::Instant;

use crate::unix_millis::millis_of;

/// How many addresses are saved per map, besides the known peers.
pub const MAX_HEARD_OF: usize = 200;
/// An address that hasn't been heard of for this long is dropped.
pub const HEARD_OF_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// How many addresses that no other peer has listed are taken from one peer.
pub const MAX_FROM_ONE_PEER: usize = 50;

/// How long a change waits for more before it is saved.
const SAVE_AFTER: Duration = Duration::from_secs(5);
/// The least time between two saves, however much peers send.
const SAVE_INTERVAL: Duration = Duration::from_secs(60);

const HOUR_MS: u64 = 60 * 60 * 1000;

/// One map's saved addresses, as its network task keeps them.
#[derive(Debug, Default)]
pub(crate) struct HeardOf {
    addresses: BTreeMap<OnionAddr, Address>,
    /// When each known peer was online.
    known: BTreeMap<OnionAddr, SeenOnline>,
    save_at: Option<Instant>,
    saved_at: Option<Instant>,
}

/// [`HeardOf`] as it is saved in `map.json`.
#[derive(Debug)]
pub(crate) struct Saved {
    heard_of: BTreeMap<String, SeenOnline>,
    known_seen: BTreeMap<String, SeenOnline>,
}

impl Saved {
    pub fn store(self, record: &mut MapRecord) {
        record.heard_of = self.heard_of;
        record.known_seen = self.known_seen;
    }
}

#[derive(Debug)]
struct Address {
    seen: SeenOnline,
    listed_by: ListedBy,
}

/// Which peers have listed an address since the map started.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ListedBy {
    /// None yet: it was saved before.
    Nobody,
    One(OnionAddr),
    Several,
}

impl HeardOf {
    /// As saved in `record`, at `now`.
    pub fn load(record: &MapRecord, now: Timestamp) -> Self {
        let parse = |(addr, seen): (&String, &SeenOnline)| Some((addr.parse().ok()?, *seen));
        let mut heard_of = Self {
            addresses: (record.heard_of.iter().filter_map(parse))
                .map(|(addr, seen)| {
                    let listed_by = ListedBy::Nobody;
                    (addr, Address { seen, listed_by })
                })
                .collect(),
            known: record.known_seen.iter().filter_map(parse).collect(),
            ..Self::default()
        };
        heard_of.drop_old(now);
        while heard_of.addresses.len() > MAX_HEARD_OF {
            heard_of.drop_oldest(|_| false);
        }
        heard_of
    }

    /// What is to be saved now.
    pub fn save(&mut self) -> Saved {
        self.save_at = None;
        self.saved_at = Some(Instant::now());
        let text = |addr: &OnionAddr| addr.as_str().to_owned();
        Saved {
            heard_of: (self.addresses.iter())
                .map(|(addr, a)| (text(addr), a.seen))
                .collect(),
            known_seen: (self.known.iter()).map(|(a, s)| (text(a), *s)).collect(),
        }
    }

    /// `addr` was online at `at`, as `via` said. `is_known` says whether it
    /// is a known peer, and `on_list` which addresses are on the online list
    /// now.
    pub fn saw_online(
        &mut self,
        addr: &OnionAddr,
        via: &OnionAddr,
        at: Timestamp,
        is_known: bool,
        on_list: impl Fn(&OnionAddr) -> bool,
    ) {
        let at = u64::try_from(at.0).unwrap_or_default();
        if is_known {
            let seen = self.known.entry(addr.clone()).or_default();
            if note(seen, at) {
                self.changed();
            }
            return;
        }
        if let Some(address) = self.addresses.get_mut(addr) {
            address.listed_by = match &address.listed_by {
                ListedBy::Nobody => ListedBy::One(via.clone()),
                ListedBy::One(other) if other == via => ListedBy::One(via.clone()),
                ListedBy::One(_) | ListedBy::Several => ListedBy::Several,
            };
            if note(&mut address.seen, at) {
                self.changed();
            }
            return;
        }
        let listed_by = ListedBy::One(via.clone());
        let from_it = self.addresses.values();
        let from_it = from_it.filter(|a| a.listed_by == listed_by).count();
        if from_it >= MAX_FROM_ONE_PEER
            || (self.addresses.len() >= MAX_HEARD_OF && !self.drop_oldest(on_list))
        {
            return;
        }
        let mut seen = SeenOnline::default();
        note(&mut seen, at);
        (self.addresses).insert(addr.clone(), Address { seen, listed_by });
        self.changed();
    }

    /// `addr` is a known peer from now on.
    pub fn is_known_now(&mut self, addr: &OnionAddr) {
        if let Some(address) = self.addresses.remove(addr) {
            self.known.insert(addr.clone(), address.seen);
            self.changed();
        }
    }

    /// Drops `addr`, known or not: this member dropped or forgot it.
    pub fn forget(&mut self, addr: &OnionAddr) {
        let heard_of = self.addresses.remove(addr).is_some();
        if self.known.remove(addr).is_some() || heard_of {
            self.changed();
        }
    }

    /// Drops the addresses not heard of for [`HEARD_OF_FOR`] at `now`.
    pub fn drop_old(&mut self, now: Timestamp) {
        let now = u64::try_from(now.0).unwrap_or_default();
        let too_old = millis_of(HEARD_OF_FOR);
        let before = self.addresses.len();
        self.addresses
            .retain(|_, a| now.saturating_sub(a.seen.last_heard_at) < too_old);
        if self.addresses.len() != before {
            self.changed();
        }
    }

    /// The saved addresses that aren't known peers.
    pub fn addresses(&self) -> impl Iterator<Item = &OnionAddr> {
        self.addresses.keys()
    }

    pub fn contains(&self, addr: &OnionAddr) -> bool {
        self.addresses.contains_key(addr)
    }

    /// Whether `addr` has been online around this time of day: in the hour
    /// of `now`, or the one before or after.
    pub fn online_around(&self, addr: &OnionAddr, now: Timestamp) -> bool {
        let seen = self.addresses.get(addr).map(|a| a.seen);
        let hours = seen
            .or_else(|| self.known.get(addr).copied())
            .map_or(0, |s| s.hours);
        let hour = u64::try_from(now.0).unwrap_or_default() / HOUR_MS;
        [hour + 23, hour, hour + 1]
            .iter()
            .any(|hour| hours & (1 << (hour % 24)) != 0)
    }

    /// When it is due to be saved, if anything changed.
    pub fn save_at(&self) -> Option<Instant> {
        self.save_at
    }

    fn changed(&mut self) {
        let soonest = self.saved_at.map(|at| at + SAVE_INTERVAL);
        let at = Instant::now() + SAVE_AFTER;
        self.save_at
            .get_or_insert(soonest.map_or(at, |s| s.max(at)));
    }

    /// Drops the address heard of longest ago among those not to `keep`.
    /// `false` if there is none.
    fn drop_oldest(&mut self, keep: impl Fn(&OnionAddr) -> bool) -> bool {
        let oldest = (self.addresses.iter())
            .filter(|(addr, _)| !keep(addr))
            .min_by_key(|(_, a)| a.seen.last_heard_at)
            .map(|(addr, _)| addr.clone());
        oldest.is_some_and(|addr| self.addresses.remove(&addr).is_some())
    }
}

/// Notes that an address was online at `at`. `true` if that is worth saving:
/// it hadn't been in that hour yet.
fn note(seen: &mut SeenOnline, at: u64) -> bool {
    let another_hour = at / HOUR_MS != seen.last_heard_at / HOUR_MS;
    seen.last_heard_at = seen.last_heard_at.max(at);
    seen.hours |= 1 << (at / HOUR_MS % 24);
    another_hour
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 60 * 60 * 1000;
    const DAY: i64 = 24 * HOUR;
    /// 2026-12-24T12:00:00Z.
    const NOON: i64 = 1_798_113_600_000;

    fn addr(n: u32) -> OnionAddr {
        let mut key = [0; 32];
        key[..4].copy_from_slice(&n.to_be_bytes());
        OnionAddr::from_public_key(key)
    }

    fn listed(heard_of: &mut HeardOf, n: u32, via: u32, at: i64, on_list: &[u32]) {
        let on_list: Vec<OnionAddr> = on_list.iter().map(|n| addr(*n)).collect();
        let via = addr(via);
        heard_of.saw_online(&addr(n), &via, Timestamp(at), false, |a| {
            on_list.contains(a)
        });
    }

    fn record() -> MapRecord {
        MapRecord {
            map_id: polarized_core::MapId([1; 16]),
            epoch: None,
            onion_nickname: "pz-test".to_owned(),
            actor_id: polarized_core::ActorId(vec![1]),
            secret: polarized_store::MapSecret([1; 32]),
            switches: BTreeMap::new(),
            switch_default: false,
            known_peers: Vec::new(),
            heard_of: BTreeMap::new(),
            known_seen: BTreeMap::new(),
            policy: None,
            gate_drops: Default::default(),
            roles: None,
            presence_shown: BTreeMap::new(),
        }
    }

    #[tokio::test]
    async fn an_address_is_dropped_14_days_after_it_was_last_heard_of() {
        let mut heard_of = HeardOf::default();
        listed(&mut heard_of, 1, 9, NOON, &[]);
        listed(&mut heard_of, 2, 9, NOON, &[]);
        listed(&mut heard_of, 2, 9, NOON + DAY, &[]);
        let mut saved = record();
        heard_of.save().store(&mut saved);

        let after = |ms| HeardOf::load(&saved, Timestamp(NOON + ms));
        assert_eq!(after(14 * DAY - 1).addresses().count(), 2);
        let later = after(14 * DAY);
        assert_eq!(later.addresses().collect::<Vec<_>>(), [&addr(2)]);
        assert_eq!(after(15 * DAY).addresses().count(), 0);
    }

    #[tokio::test]
    async fn an_address_was_online_around_this_hour_if_it_was_within_one_of_it() {
        let mut heard_of = HeardOf::default();
        listed(&mut heard_of, 1, 9, NOON + HOUR / 2, &[]);
        // Midnight, whose neighbours are on two different days.
        listed(&mut heard_of, 2, 9, NOON + 12 * HOUR, &[]);
        let around = |n, at| heard_of.online_around(&addr(n), Timestamp(at));
        let days_later = NOON + 3 * DAY;
        for (hours, is) in [(-2, false), (-1, true), (0, true), (1, true), (2, false)] {
            assert_eq!(around(1, days_later + hours * HOUR), is, "{hours}");
            assert_eq!(around(2, days_later + (12 + hours) * HOUR), is, "{hours}");
        }
    }

    #[tokio::test]
    async fn one_peers_addresses_do_not_push_out_those_on_the_online_list() {
        let mut heard_of = HeardOf::default();
        // Four peers list 50 each, which are all online but the first.
        let online: Vec<u32> = (1..200).collect();
        for n in 0..200 {
            listed(
                &mut heard_of,
                n,
                1000 + n / 50,
                NOON + i64::from(n),
                &online,
            );
        }
        assert_eq!(heard_of.addresses().count(), MAX_HEARD_OF);
        for n in 5000..6000 {
            listed(&mut heard_of, n, 2000, NOON + HOUR, &online);
        }
        assert_eq!(heard_of.addresses().count(), MAX_HEARD_OF);
        assert!(online.iter().all(|n| heard_of.contains(&addr(*n))));
        let made_up = (5000..6000).filter(|n| heard_of.contains(&addr(*n)));
        assert_eq!(made_up.count(), 1, "in place of the first");
    }

    #[tokio::test]
    async fn one_peer_gets_50_addresses_in_that_no_other_lists() {
        let mut heard_of = HeardOf::default();
        for n in 0..1000 {
            listed(&mut heard_of, n, 2000, NOON, &[]);
        }
        assert_eq!(heard_of.addresses().count(), MAX_FROM_ONE_PEER);
        // One that another lists too doesn't count any more.
        listed(&mut heard_of, 0, 2001, NOON, &[]);
        listed(&mut heard_of, 1000, 2000, NOON, &[]);
        assert_eq!(heard_of.addresses().count(), MAX_FROM_ONE_PEER + 1);
    }

    #[tokio::test]
    async fn a_known_peers_hours_are_kept_apart_from_the_addresses() {
        let mut heard_of = HeardOf::default();
        listed(&mut heard_of, 1, 9, NOON, &[]);
        heard_of.is_known_now(&addr(1));
        heard_of.saw_online(&addr(1), &addr(1), Timestamp(NOON + 3 * HOUR), true, |_| {
            false
        });
        assert_eq!(heard_of.addresses().count(), 0);
        let mut saved = record();
        heard_of.save().store(&mut saved);
        assert!(saved.heard_of.is_empty());
        let seen = saved.known_seen[addr(1).as_str()];
        assert_eq!(seen.hours, 1 << 12 | 1 << 15);

        heard_of.forget(&addr(1));
        heard_of.save().store(&mut saved);
        assert!(saved.known_seen.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn changes_are_saved_within_5_seconds_and_at_most_once_a_minute() {
        let mut heard_of = HeardOf::default();
        assert_eq!(heard_of.save_at(), None);
        let start = Instant::now();
        listed(&mut heard_of, 1, 9, NOON, &[]);
        listed(&mut heard_of, 2, 9, NOON, &[]);
        assert_eq!(heard_of.save_at(), Some(start + SAVE_AFTER));
        heard_of.save();
        // Heard of again within the same hour: nothing worth saving.
        listed(&mut heard_of, 1, 9, NOON + 60_000, &[]);
        assert_eq!(heard_of.save_at(), None);
        listed(&mut heard_of, 3, 9, NOON, &[]);
        assert_eq!(heard_of.save_at(), Some(start + SAVE_INTERVAL));
    }
}
