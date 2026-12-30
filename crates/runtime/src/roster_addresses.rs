//! The members' addresses on the map's roster (ADR 0017), as a source of
//! addresses to dial (ADR 0022): so members who were never online together
//! still find each other.
//!
//! The roster isn't signed: any member can put any number of made-up
//! addresses on it. So only so many are considered, and
//! [`connections`](crate::connections) dials them last, within limits of
//! their own.

use std::collections::BTreeSet;

use polarized_core::RosterEntry;
use polarized_net::OnionAddr;

use crate::random_below;

/// How many of the roster's addresses are considered per map. If there are
/// more, which ones is random: nothing an entry says can be relied on.
pub const MAX_ROSTER_ADDRESSES: usize = 200;

/// The addresses taken from one map's roster, as its network task keeps
/// them. Never saved: the map has the roster.
#[derive(Debug, Default)]
pub(crate) struct RosterAddresses(BTreeSet<OnionAddr>);

impl RosterAddresses {
    /// Follows a change of `roster`, or of which characters the map `admits`:
    /// a member counts only if one of its characters is. One already taken
    /// stays while it is there, so entries added later can't push it out.
    pub fn update(&mut self, roster: &[RosterEntry], me: &OnionAddr, admits: impl Fn(u64) -> bool) {
        let members: BTreeSet<&str> = (roster.iter())
            .filter(|entry| admits(entry.character_id))
            .map(|entry| entry.member.as_str())
            .collect();
        let mut on_roster: BTreeSet<OnionAddr> = (members.into_iter())
            .filter_map(|member| member.parse().ok())
            .filter(|addr| addr != me)
            .collect();
        self.0.retain(|addr| on_roster.remove(addr));
        let mut others: Vec<OnionAddr> = on_roster.into_iter().collect();
        while self.0.len() < MAX_ROSTER_ADDRESSES && !others.is_empty() {
            self.0
                .insert(others.swap_remove(random_below(others.len())));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &OnionAddr> {
        self.0.iter()
    }

    pub fn contains(&self, addr: &OnionAddr) -> bool {
        self.0.contains(addr)
    }
}

#[cfg(test)]
mod tests {
    use polarized_core::Timestamp;

    use super::*;

    fn addr(n: u32) -> OnionAddr {
        let mut key = [0; 32];
        key[..4].copy_from_slice(&n.to_be_bytes());
        OnionAddr::from_public_key(key)
    }

    fn entry(member: &str, character_id: u64) -> RosterEntry {
        RosterEntry {
            character_id,
            name: "Pilot".to_owned(),
            member: member.to_owned(),
            joined_at: Timestamp(1),
        }
    }

    fn entries(members: std::ops::Range<u32>) -> Vec<RosterEntry> {
        members
            .map(|n| entry(addr(n).as_str(), u64::from(n)))
            .collect()
    }

    fn taken(addresses: &RosterAddresses) -> Vec<OnionAddr> {
        addresses.iter().cloned().collect()
    }

    #[test]
    fn each_other_member_counts_once_and_malformed_addresses_do_not() {
        let other = addr(1);
        let roster = [
            entry(other.as_str(), 1),
            entry(other.as_str(), 2),
            entry(&other.as_str().to_ascii_uppercase(), 3),
            entry(addr(0).as_str(), 4),
            entry("", 5),
            entry("example.com", 6),
            entry(&other.as_str().replace(".onion", ""), 7),
            entry(&format!("x/{}", other.as_str()), 8),
        ];
        let mut addresses = RosterAddresses::default();
        addresses.update(&roster, &addr(0), |_| true);
        assert_eq!(taken(&addresses), [other]);
        addresses.update(&roster[3..], &addr(0), |_| true);
        assert_eq!(taken(&addresses), []);
    }

    #[test]
    fn a_member_counts_while_one_of_its_characters_is_admitted() {
        let (one, two) = (addr(1), addr(2));
        let roster = [
            entry(one.as_str(), 1),
            entry(one.as_str(), 2),
            entry(two.as_str(), 3),
        ];
        let mut addresses = RosterAddresses::default();
        for (admitted, expected) in [
            (vec![2], vec![one.clone()]),
            (vec![2, 3], vec![one.clone(), two.clone()]),
            (vec![3], vec![two.clone()]),
            (vec![], vec![]),
        ] {
            addresses.update(&roster, &addr(0), |id| admitted.contains(&id));
            assert_eq!(
                BTreeSet::from_iter(taken(&addresses)),
                expected.into_iter().collect()
            );
        }
    }

    #[test]
    fn at_most_200_are_taken_at_random_and_later_ones_push_none_out() {
        let mut addresses = RosterAddresses::default();
        addresses.update(&entries(1..101), &addr(0), |_| true);
        assert_eq!(addresses.iter().count(), 100);
        addresses.update(&entries(1..5001), &addr(0), |_| true);
        assert_eq!(addresses.iter().count(), 200);
        assert!((1..101).all(|n| addresses.contains(&addr(n))));
        let first = taken(&addresses);
        addresses.update(&entries(1..6001), &addr(0), |_| true);
        assert_eq!(taken(&addresses), first);

        // Which ones is random.
        let mut other = RosterAddresses::default();
        other.update(&entries(1..5001), &addr(0), |_| true);
        assert_ne!(taken(&other), first);

        // Places that become free are taken.
        addresses.update(&entries(101..5001), &addr(0), |_| true);
        assert_eq!(addresses.iter().count(), 200);
        assert!((1..101).all(|n| !addresses.contains(&addr(n))));
    }
}
