# Members pass an online list on, and each connects to about ten others

Members only knew the addresses in their invite and those that had connected to them. Two members who both joined through a third never met, so once that one went offline they stopped getting each other's changes and presence, though both were online. Now each member tells its peers which members it knows to be online, with their presence, and picks whom to connect to from that. See [Members share their known peers' addresses, so everyone in a map connects](https://github.com/arrglarks/polarized/issues/680).

## The online list

- **Each entry is one member's own last report**: its onion key, its characters (none for an always-on member in an ungated map) or that it is gone, which **run** of the member it is from, its number within that run, and its age. A run starts when the member does and is numbered by its clock, so run and number tell which of two reports is newer whichever way they came, also after a restart. If a member's clock went back, its peers show it the newer report they hold, and it goes on from there.
- **A member passes on only reports newer than the one it held**, once, and never to a peer that has it already. Nothing it does makes a report younger: an age is sent rather than a time, because clocks differ. So a member that vanishes goes stale 150 s after its last report and is dropped after 10 minutes everywhere, however many members the report went through. That one is gone is passed on the same way.
- **What a member says of itself in a live session counts more than what others say of it.** A newer report that others pass on counts once the session has ended, so a goodbye that reached only them isn't lost.
- The list replaces the presence message: a member's own entry comes first in the first message of a session, and its presence is the same data as everyone else's.
- A list stays within its map (ADR 0003).

## Whom a member connects to

- **About 10 sessions per map.** With 11 or fewer members online, everyone connects to everyone. Above that the online members' addresses, sorted, form a ring: each member dials the 3 after its own, which keeps the map in one piece, and fills up with random online members. One it can't reach is passed over in the ring, but still dialed when it is due.
- **A full member still accepts**, up to 15 sessions, so that someone whose invite lists only that member gets in. It sends the newcomer its list, then closes a random session, but never one with a ring neighbour, and leaves a new session alone for 30 s, unless it has 15 and they are all new. It says that the session was **surplus**, so the peer isn't shown as unreachable and neither side redials at once. A member told so is content with 9 sessions until it loses one some other way. Otherwise members would close and dial for ever when their numbers don't add up.
- **About every 30 minutes** a member dials one saved address that isn't on its list, unless it has 15 sessions. That joins groups that found each other separately.
- **Addresses heard of are saved**, up to 200 per map in `map.json`, with when each was last heard of and at which hours of the day (UTC). They are dropped after 14 days without news. At startup a member dials up to 10 of its known peers and saved addresses at once, every other one from those seen online around this hour, until it has enough sessions or has tried them all.
- **The map's roster is the last source of addresses** ([#719](https://github.com/arrglarks/polarized/issues/719)). An address is only saved if its member was online when a peer listed it. So if A and C have each only ever been online with B, neither hears of the other. But each entry on the roster names its member's address (ADR 0017), and it syncs with the map. Those that are neither known peers, listed nor heard of are dialed once all of the others have been tried, and only while a member has too few sessions. Each is tried once per run, then again only while the member has no session at all. The dial every 30 minutes can go to one too. Nothing more is saved for this, and no address is given up for good: the roster doesn't say when a member was last online.
- **An unreachable peer** is dialed again after 60 s, then after twice as long each time, up to 15 minutes. That starts over when it connects, when a peer starts listing it as online, and when the computer wakes up.
- **A known peer that refused this member, or that it dropped,** is dialed however many sessions there are, whenever that is due (hourly for a dropped one, ADR 0014), until the two connect. Otherwise nothing would show that they get on again, as nothing others say of a dropped peer is taken.
- **A second invite to a map adds its addresses to the known peers** ([#706](https://github.com/arrglarks/polarized/issues/706)). It is for a member that can't reach anyone it knows. The new ones come after those it had, and nothing else about the map changes. They, and any it lists that were known but unreachable, are due at once, but still only dialed while the member has too few sessions. One that either side dropped or refused keeps its wait, even if it was forgotten and the invite makes it a known peer again (then only until a restart, ADR 0014): being in an invite says nothing about whether it passes. In a gated map with no character switched on they are dialed once one is, apart from the fetches of signed snapshots from known peers (ADR 0018). The invite must match the map's secret, access policy and owner key, as members that differ in one never sync.

The numbers are starting values, named constants in `runtime`.

## Trust

- **Entries passed on are unproven.** Any member can make up members and presence, as it can kills (ADR 0019) and edits (ADR 0004). They are for display, and for choosing whom to dial: every address still goes through the handshake and, in a gated map, the gate.
- **In a gated map** a member passes on a connected peer's characters only if they passed its own check, and the receiver leaves out those not on the ACL. A character outside the access policy can be shown if a member passes it on, which is accepted: nothing passed on ever counts towards the gate. A peer that a member dropped is neither listed nor shown by it, whoever lists it, until it passes. If it isn't a known peer (any more), that ends after an hour, or when the ACL changes. Until then nothing dials it, not even if it is on the roster.
- **One peer can't crowd out the rest.** A message has at most 100 entries and 32 KiB, with 4 KiB of characters each, and one a second is taken after a burst of 10. Of the members and addresses that no other peer lists, at most 50 are taken from one peer. New ones never push out known peers or those another connected peer lists. Addresses only heard of are dialed at most 10 at a time, and past the first 20 one per 5 s, besides the one every 30 minutes. An entry holds the 32-byte key, so an address can't be malformed, only made up.
- **Nor can made-up entries on the roster.** Any member can write any number of them. At most 200 addresses per map are considered, picked at random if there are more, since an entry's `joined_at` can be made up too. One that was picked stays while it is on the roster. They are dialed at most 3 at a time, and past the first 10 one per 30 s, besides the one every 30 minutes. These limits are apart from those for addresses heard of, and such dials take no place from other members, so dead addresses on the roster don't hold up members that are online.
- **In a map with an ACL** (ADR 0018), an address on the roster counts only while one of its characters there is on it. Once either side has refused the other for good (`NotAllowed`, `NotAdmitted`), it waits at least an hour, unless this member had refused it and the ACL changes.

## Considered options

- **Everyone connects to everyone.** Simple, but each Tor circuit costs both sides, and every edit is sent once per session. With 30 members that is 435 connections.
- **Passing on only addresses, with presence still from direct sessions.** Enough while everyone connects to everyone. Above 11 members nobody would see all the others.
- **Only random members.** Usually connected, but nothing guarantees it. The ring does, as long as members have the same list.
- **Passing on members that are offline**, with when they were last seen. That would also cover those who never switched on a character, and so aren't on the roster. But it takes new protocol versions, so it can wait for a change that needs them anyway.
- **Times instead of ages.** Members' clocks can be minutes apart, which is more than it takes to go stale.
- **Proving entries with a signature.** The onion key could sign them, but Arti may not expose it (ADR 0006), and whoever holds the secret can already vandalise the map.

## Consequences

- An unknown message closes the session, so this takes new protocol versions for all three kinds of map: 10, 11 and 12 (ADR 0006). Members on older versions can't sync with those on newer ones until they update.
- Every member learns the address of every other one that is online. Invites already gave out up to 8.
- A character that starts to pass the gate, or stops, reaches members not connected to its own with that member's next report, up to a minute later.
- A member can keep another from being seen by those not connected to it, by reporting a higher run for it. That lasts while it keeps doing so, and doesn't keep the two from connecting.
- Members find each other through the roster as soon as one of the two has the update, as either can dial the other.
- Kills still travel as in ADR 0019, and now reach everyone because everyone is connected.
